//! `TagMultiSelect` primitive: composes `Selection` (`Multi` + Shift-range + All/Clear)
//! + horizontal `RovingFocus` + `FocusRecovery`.

use serde_json::Value;

use crate::agent::{AgentAction, AgentError, AgentItem, AgentSchema};
use crate::behaviors::{
    RovingFocus, RovingItem, RovingOutcome, RovingState, Selection, SelectionState,
};
use crate::change::{Change, ChangeOutcome, ChangePolicy, Source};
use crate::effect::{Effects, UiEffect};
use crate::input::{Key, KeyEvent};
use crate::slot::{FocusMode, Orientation, Slot, SlotSpec};
use crate::{Primitive, StepOutput};

#[derive(Clone, Copy, Debug)]
pub struct TagOption<'a> {
    pub key: &'a str,
    pub label: &'a str,
    pub code: &'a str,
}

impl<'a> TagOption<'a> {
    pub const fn new(key: &'a str, label: &'a str, code: &'a str) -> Self {
        Self { key, label, code }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultiSelectState {
    pub selection: SelectionState,
    pub roving: RovingState,
}

impl MultiSelectState {
    pub fn with_selected(keys: impl IntoIterator<Item = &'static str>) -> Self {
        let selection = SelectionState::with_selected(keys);
        let first = selection.selected.iter().next().cloned();
        Self {
            selection,
            roving: RovingState { active: first },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MultiSelectReason {
    Toggle,
    RangeExtend,
    SelectAll,
    Clear,
    Agent,
}

impl std::fmt::Display for MultiSelectReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Toggle => "toggle",
            Self::RangeExtend => "range-extend",
            Self::SelectAll => "select-all",
            Self::Clear => "clear",
            Self::Agent => "agent",
        })
    }
}

#[derive(Clone, Debug)]
pub enum MultiSelectAction {
    Press { key: String, extend: bool },
    SelectAll,
    Clear,
    SetSelected(Vec<String>),
    KeyDown(KeyEvent),
}

#[derive(Clone, Copy, Debug)]
pub struct MultiSelectOptions<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub items: &'a [TagOption<'a>],
    pub policy: ChangePolicy,
}

pub struct TagItemSlot<'a> {
    pub item: TagOption<'a>,
    pub selected: bool,
    pub slot: SlotSpec<MultiSelectAction>,
}

pub struct MultiSelectSlots<'a> {
    pub list: SlotSpec<MultiSelectAction>,
    pub items: Vec<TagItemSlot<'a>>,
    pub count: usize,
}

pub struct TagMultiSelect;

const MULTI_KEYS: &[Key] = &[
    Key::Left,
    Key::Right,
    Key::Home,
    Key::End,
    Key::Enter,
    Key::Space,
];

impl Primitive for TagMultiSelect {
    const NAME: &'static str = "tag-multi-select";

    type State = MultiSelectState;
    type Options<'a> = MultiSelectOptions<'a>;
    type Action = MultiSelectAction;
    type Value = String;
    type Reason = MultiSelectReason;
    type Slots<'a> = MultiSelectSlots<'a>;

    fn step(
        state: &mut Self::State,
        opts: &Self::Options<'_>,
        action: Self::Action,
        source: Source,
    ) -> StepOutput<Self::Value, Self::Reason> {
        let sel = Selection::multi();
        let ordered: Vec<&str> = opts.items.iter().map(|i| i.key).collect();
        let roving = RovingFocus::horizontal().wrap(true).space_activates(true);
        let roving_items: Vec<RovingItem<'_>> =
            opts.items.iter().map(|i| RovingItem::enabled(i.key)).collect();

        let format_set = |st: &SelectionState| -> String {
            let v = st.ordered(&ordered);
            if v.is_empty() {
                "none".into()
            } else {
                v.join(",")
            }
        };

        let check_guard = |before: &str, target: &str, reason: MultiSelectReason| {
            let change = Change::new(before.to_owned(), target.to_owned(), reason, source);
            opts.policy
                .check(source)
                .map_err(|by| StepOutput {
                    effects: Effects::one(UiEffect::AnnounceAssertive(format!(
                        "{} blocked: {by}",
                        opts.label
                    ))),
                    change: ChangeOutcome::Blocked { change, by },
                    consumed: true,
                })
        };

        match action {
            MultiSelectAction::Press { key, extend } => {
                let before = format_set(&state.selection);
                let reason = if source == Source::Agent {
                    MultiSelectReason::Agent
                } else if extend {
                    MultiSelectReason::RangeExtend
                } else {
                    MultiSelectReason::Toggle
                };
                if let Err(blocked) = check_guard(&before, &key, reason.clone()) {
                    return blocked;
                }
                let changed = sel.press(&mut state.selection, &key, extend, &ordered);
                state.roving.set_active(key);
                let after = format_set(&state.selection);
                StepOutput {
                    effects: Effects::one(UiEffect::AnnouncePolite(format!(
                        "{}: {} selected",
                        opts.label,
                        state.selection.count()
                    ))),
                    change: if changed {
                        ChangeOutcome::Accepted(Change::new(before, after, reason, source))
                    } else {
                        ChangeOutcome::Unchanged
                    },
                    consumed: true,
                }
            }
            MultiSelectAction::SelectAll => {
                let before = format_set(&state.selection);
                let reason = if source == Source::Agent {
                    MultiSelectReason::Agent
                } else {
                    MultiSelectReason::SelectAll
                };
                if let Err(blocked) = check_guard(&before, "all", reason.clone()) {
                    return blocked;
                }
                let changed = sel.select_all(&mut state.selection, &ordered);
                let after = format_set(&state.selection);
                StepOutput {
                    effects: Effects::one(UiEffect::AnnouncePolite(format!(
                        "{}: all {} selected",
                        opts.label,
                        state.selection.count()
                    ))),
                    change: if changed {
                        ChangeOutcome::Accepted(Change::new(before, after, reason, source))
                    } else {
                        ChangeOutcome::Unchanged
                    },
                    consumed: true,
                }
            }
            MultiSelectAction::Clear => {
                let before = format_set(&state.selection);
                let reason = if source == Source::Agent {
                    MultiSelectReason::Agent
                } else {
                    MultiSelectReason::Clear
                };
                if let Err(blocked) = check_guard(&before, "none", reason.clone()) {
                    return blocked;
                }
                let changed = sel.clear(&mut state.selection);
                StepOutput {
                    effects: Effects::one(UiEffect::AnnouncePolite(format!(
                        "{}: cleared",
                        opts.label
                    ))),
                    change: if changed {
                        ChangeOutcome::Accepted(Change::new(before, "none".into(), reason, source))
                    } else {
                        ChangeOutcome::Unchanged
                    },
                    consumed: true,
                }
            }
            MultiSelectAction::SetSelected(keys) => {
                let before = format_set(&state.selection);
                let filtered: Vec<String> = keys
                    .into_iter()
                    .filter(|k| ordered.contains(&k.as_str()))
                    .collect();
                let target = if filtered.is_empty() {
                    "none".to_owned()
                } else {
                    filtered.join(",")
                };
                if let Err(blocked) = check_guard(&before, &target, MultiSelectReason::Agent) {
                    return blocked;
                }
                state.selection = SelectionState::with_selected(filtered);
                let after = format_set(&state.selection);
                StepOutput {
                    effects: Effects::one(UiEffect::AnnouncePolite(format!(
                        "{}: {} selected",
                        opts.label,
                        state.selection.count()
                    ))),
                    change: if before != after {
                        ChangeOutcome::Accepted(Change::new(
                            before,
                            after,
                            MultiSelectReason::Agent,
                            source,
                        ))
                    } else {
                        ChangeOutcome::Unchanged
                    },
                    consumed: true,
                }
            }
            MultiSelectAction::KeyDown(ev) => {
                if ev.mods.cmd && matches!(ev.key, Key::Char('a') | Key::Char('A')) {
                    return Self::step(state, opts, MultiSelectAction::SelectAll, Source::Keyboard);
                }
                roving.sync_active(&mut state.roving, None, &roving_items);
                match roving.handle_key(&mut state.roving, &ev, &roving_items) {
                    RovingOutcome::Moved(k) => {
                        if ev.mods.shift {
                            let mut out = Self::step(
                                state,
                                opts,
                                MultiSelectAction::Press {
                                    key: k.clone(),
                                    extend: true,
                                },
                                Source::Keyboard,
                            );
                            out.effects.push(UiEffect::Focus {
                                key: format!("{}/tag/{k}", opts.id),
                                ring: true,
                            });
                            out
                        } else {
                            StepOutput::effects_only(Effects::one(UiEffect::Focus {
                                key: format!("{}/tag/{k}", opts.id),
                                ring: true,
                            }))
                        }
                    }
                    RovingOutcome::Activate(k) => Self::step(
                        state,
                        opts,
                        MultiSelectAction::Press {
                            key: k,
                            extend: ev.mods.shift,
                        },
                        Source::Keyboard,
                    ),
                    RovingOutcome::Ignored => StepOutput::ignored(),
                }
            }
        }
    }

    fn slots<'a>(state: &'a Self::State, opts: &Self::Options<'a>) -> Self::Slots<'a> {
        let roving_items: Vec<RovingItem<'_>> =
            opts.items.iter().map(|i| RovingItem::enabled(i.key)).collect();

        let list = Slot::listbox(format!("{}/list", opts.id))
            .label(opts.label)
            .orientation(Orientation::Horizontal)
            .multiselectable(true)
            .keys(MULTI_KEYS)
            .on_key(|ev| Some(MultiSelectAction::KeyDown(ev.clone())))
            .build();

        let items = opts
            .items
            .iter()
            .map(|&item| {
                let selected = state.selection.is_selected(item.key);
                let tab_stop = state.roving.is_tab_stop(item.key, None, &roving_items);
                let slot = Slot::option(format!("{}/tag/{}", opts.id, item.key))
                    .label(item.label)
                    .focus(FocusMode::Roving { tab_stop })
                    .selected(selected)
                    .press(MultiSelectAction::Press {
                        key: item.key.to_owned(),
                        extend: false,
                    })
                    .build();
                TagItemSlot {
                    item,
                    selected,
                    slot,
                }
            })
            .collect();

        MultiSelectSlots {
            list,
            items,
            count: state.selection.count(),
        }
    }

    fn agent_schema(state: &Self::State, opts: &Self::Options<'_>) -> AgentSchema {
        let ordered: Vec<&str> = opts.items.iter().map(|i| i.key).collect();
        AgentSchema::new(opts.id, Self::NAME, opts.label)
            .value(state.selection.ordered(&ordered))
            .closed_items(opts.items.iter().map(|i| AgentItem {
                value: i.key.to_owned(),
                label: i.label.to_owned(),
                disabled: false,
            }))
            .action(AgentAction::new("toggle").arg("region", "string"))
            .action(AgentAction::new("setSelected").arg("regions", "string[]"))
            .action(AgentAction::new("selectAll"))
            .action(AgentAction::new("clear"))
    }

    fn agent_invoke(
        id: &str,
        action: &str,
        args: &[Value],
    ) -> Result<Self::Action, AgentError> {
        match action {
            "selectAll" => Ok(MultiSelectAction::SelectAll),
            "clear" => Ok(MultiSelectAction::Clear),
            "toggle" => {
                let key = args
                    .first()
                    .and_then(Value::as_str)
                    .ok_or_else(|| AgentError::InvalidArgs {
                        component: id.to_owned(),
                        action: action.to_owned(),
                        message: "expected string arg `region`".into(),
                    })?;
                Ok(MultiSelectAction::Press {
                    key: key.to_owned(),
                    extend: false,
                })
            }
            "setSelected" => {
                let arr = args
                    .first()
                    .and_then(Value::as_array)
                    .ok_or_else(|| AgentError::InvalidArgs {
                        component: id.to_owned(),
                        action: action.to_owned(),
                        message: "expected string array arg `regions`".into(),
                    })?;
                let keys: Vec<String> = arr
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect();
                Ok(MultiSelectAction::SetSelected(keys))
            }
            _ => Err(AgentError::UnknownAction {
                component: id.to_owned(),
                action: action.to_owned(),
            }),
        }
    }
}
