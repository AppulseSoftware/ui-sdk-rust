//! `SegmentedTabs` primitive: composes horizontal `RovingFocus` + tabpanel linkage.

use serde_json::Value;

use crate::agent::{AgentAction, AgentError, AgentItem, AgentSchema};
use crate::behaviors::{RovingFocus, RovingItem, RovingOutcome, RovingState};
use crate::change::{Change, ChangeOutcome, ChangePolicy, Source};
use crate::effect::{Effects, UiEffect};
use crate::input::{Key, KeyEvent};
use crate::slot::{FocusMode, Orientation, Slot, SlotSpec};
use crate::{Primitive, StepOutput};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabActivation {
    #[default]
    Automatic,
    Manual,
}

#[derive(Clone, Copy, Debug)]
pub struct TabItem<'a> {
    pub key: &'a str,
    pub label: &'a str,
    pub disabled: bool,
}

impl<'a> TabItem<'a> {
    pub const fn new(key: &'a str, label: &'a str) -> Self {
        Self {
            key,
            label,
            disabled: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabState {
    pub value: String,
    pub roving: RovingState,
}

impl TabState {
    pub fn new(initial: impl Into<String>) -> Self {
        let initial = initial.into();
        Self {
            roving: RovingState {
                active: Some(initial.clone()),
            },
            value: initial,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TabReason {
    TabPress,
    ArrowNav,
    KeyboardActivate,
    Agent,
}

impl std::fmt::Display for TabReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::TabPress => "tab-press",
            Self::ArrowNav => "arrow-nav",
            Self::KeyboardActivate => "keyboard-activate",
            Self::Agent => "agent",
        })
    }
}

#[derive(Clone, Debug)]
pub enum TabAction {
    Select(String, TabReason),
    KeyDown(KeyEvent),
}

#[derive(Clone, Copy, Debug)]
pub struct TabOptions<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub items: &'a [TabItem<'a>],
    pub activation: TabActivation,
    pub policy: ChangePolicy,
}

pub struct TabItemSlot<'a> {
    pub item: TabItem<'a>,
    pub selected: bool,
    pub focused: bool,
    pub slot: SlotSpec<TabAction>,
}

pub struct TabSlots<'a> {
    pub list: SlotSpec<TabAction>,
    pub tabs: Vec<TabItemSlot<'a>>,
    pub panel: SlotSpec<TabAction>,
}

pub struct SegmentedTabs;

const TABLIST_KEYS: &[Key] = &[Key::Left, Key::Right, Key::Home, Key::End];

impl Primitive for SegmentedTabs {
    const NAME: &'static str = "segmented-tabs";

    type State = TabState;
    type Options<'a> = TabOptions<'a>;
    type Action = TabAction;
    type Value = String;
    type Reason = TabReason;
    type Slots<'a> = TabSlots<'a>;

    fn step(
        state: &mut Self::State,
        opts: &Self::Options<'_>,
        action: Self::Action,
        source: Source,
    ) -> StepOutput<Self::Value, Self::Reason> {
        let roving = RovingFocus::horizontal().wrap(true).space_activates(true);
        let items: Vec<RovingItem<'_>> = opts
            .items
            .iter()
            .map(|i| RovingItem::new(i.key, i.disabled))
            .collect();

        match action {
            TabAction::Select(next, reason) => {
                if !opts.items.iter().any(|i| i.key == next && !i.disabled) {
                    return StepOutput::ignored();
                }
                let change = Change::new(state.value.clone(), next.clone(), reason, source);
                if let Err(by) = opts.policy.check(source) {
                    return StepOutput {
                        effects: Effects::none(),
                        change: ChangeOutcome::Blocked { change, by },
                        consumed: true,
                    };
                }
                let changed = state.value != next;
                state.value = next.clone();
                state.roving.set_active(&next);
                StepOutput {
                    effects: Effects::none(),
                    change: if changed {
                        ChangeOutcome::Accepted(change)
                    } else {
                        ChangeOutcome::Unchanged
                    },
                    consumed: true,
                }
            }
            TabAction::KeyDown(ev) => {
                roving.sync_active(&mut state.roving, Some(&state.value), &items);
                match roving.handle_key(&mut state.roving, &ev, &items) {
                    RovingOutcome::Moved(key) => {
                        let focus = UiEffect::Focus {
                            key: format!("{}/tab/{key}", opts.id),
                            ring: true,
                        };
                        if opts.activation == TabActivation::Automatic {
                            let mut out = Self::step(
                                state,
                                opts,
                                TabAction::Select(key, TabReason::ArrowNav),
                                Source::Keyboard,
                            );
                            out.effects.push(focus);
                            out
                        } else {
                            StepOutput::effects_only(Effects::one(focus))
                        }
                    }
                    RovingOutcome::Activate(key) => Self::step(
                        state,
                        opts,
                        TabAction::Select(key, TabReason::KeyboardActivate),
                        Source::Keyboard,
                    ),
                    RovingOutcome::Ignored => StepOutput::ignored(),
                }
            }
        }
    }

    fn slots<'a>(state: &'a Self::State, opts: &Self::Options<'a>) -> Self::Slots<'a> {
        let items: Vec<RovingItem<'_>> = opts
            .items
            .iter()
            .map(|i| RovingItem::new(i.key, i.disabled))
            .collect();

        let list = Slot::tablist(format!("{}/list", opts.id))
            .label(opts.label)
            .orientation(Orientation::Horizontal)
            .keys(TABLIST_KEYS)
            .on_key(|ev| Some(TabAction::KeyDown(ev.clone())))
            .build();

        let tabs = opts
            .items
            .iter()
            .map(|&item| {
                let selected = state.value == item.key;
                let focused = state.roving.is_active(item.key);
                let tab_stop = state
                    .roving
                    .is_tab_stop(item.key, Some(&state.value), &items);
                let slot = Slot::tab(format!("{}/tab/{}", opts.id, item.key))
                    .label(item.label)
                    .disabled(item.disabled)
                    .focus(if item.disabled {
                        FocusMode::None
                    } else {
                        FocusMode::Roving { tab_stop }
                    })
                    .selected(selected)
                    .controls(format!("{}/panel", opts.id))
                    .press(TabAction::Select(item.key.to_owned(), TabReason::TabPress))
                    .build();
                TabItemSlot {
                    item,
                    selected,
                    focused,
                    slot,
                }
            })
            .collect();

        let panel = Slot::tabpanel(format!("{}/panel", opts.id))
            .labelled_by(format!("{}/tab/{}", opts.id, state.value))
            .build();

        TabSlots { list, tabs, panel }
    }

    fn agent_schema(state: &Self::State, opts: &Self::Options<'_>) -> AgentSchema {
        AgentSchema::new(opts.id, Self::NAME, opts.label)
            .value(state.value.clone())
            .closed_items(opts.items.iter().map(|i| AgentItem {
                value: i.key.to_owned(),
                label: i.label.to_owned(),
                disabled: i.disabled,
            }))
            .action(AgentAction::new("select").arg("tab", "string"))
    }

    fn agent_invoke(
        id: &str,
        action: &str,
        args: &[Value],
    ) -> Result<Self::Action, AgentError> {
        match action {
            "select" => {
                let val = args
                    .first()
                    .and_then(Value::as_str)
                    .ok_or_else(|| AgentError::InvalidArgs {
                        component: id.to_owned(),
                        action: action.to_owned(),
                        message: "expected string arg `tab`".into(),
                    })?;
                Ok(TabAction::Select(val.to_owned(), TabReason::Agent))
            }
            _ => Err(AgentError::UnknownAction {
                component: id.to_owned(),
                action: action.to_owned(),
            }),
        }
    }
}
