//! `EnvPicker` primitive: composes `Popup` + `RovingFocus` + `Typeahead` + `fuzzy_score`.

use serde_json::Value;

use crate::agent::{AgentAction, AgentError, AgentItem, AgentSchema};
use crate::behaviors::{
    DismissReason, Popup, PopupPreset, PopupState, RovingFocus, RovingItem, RovingOutcome,
    RovingState, Typeahead, TypeaheadState,
};
use crate::change::{Change, ChangeOutcome, ChangePolicy, Source};
use crate::effect::{Effects, UiEffect};
use crate::input::{Key, KeyEvent};
use crate::slot::{Align, FocusMode, HasPopup, Orientation, Side, Slot, SlotSpec};
use crate::{Primitive, StepOutput};

#[derive(Clone, Copy, Debug)]
pub struct PickerItem<'a> {
    pub key: &'a str,
    pub label: &'a str,
    pub detail: &'a str,
    pub disabled: bool,
}

impl<'a> PickerItem<'a> {
    pub const fn new(key: &'a str, label: &'a str, detail: &'a str) -> Self {
        Self {
            key,
            label,
            detail,
            disabled: false,
        }
    }

    pub const fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PickerState {
    pub value: String,
    pub popup: PopupState,
    pub roving: RovingState,
    pub typeahead: TypeaheadState,
}

impl PickerState {
    pub fn new(initial: impl Into<String>) -> Self {
        let initial = initial.into();
        Self {
            roving: RovingState {
                active: Some(initial.clone()),
            },
            value: initial,
            popup: PopupState::default(),
            typeahead: TypeaheadState::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PickerReason {
    TriggerPress,
    ItemPress,
    KeyboardActivate,
    Typeahead,
    Escape,
    OutsidePress,
    Agent,
}

impl std::fmt::Display for PickerReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::TriggerPress => "trigger-press",
            Self::ItemPress => "item-press",
            Self::KeyboardActivate => "keyboard-activate",
            Self::Typeahead => "typeahead",
            Self::Escape => "escape",
            Self::OutsidePress => "outside-press",
            Self::Agent => "agent",
        })
    }
}

#[derive(Clone, Debug)]
pub enum PickerAction {
    Toggle,
    Open,
    Close(DismissReason),
    Select(String, PickerReason),
    KeyDown(KeyEvent),
    Hover(String),
}

#[derive(Clone, Copy, Debug)]
pub struct PickerOptions<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub items: &'a [PickerItem<'a>],
    pub policy: ChangePolicy,
}

pub struct PickerItemSlot<'a> {
    pub item: PickerItem<'a>,
    pub selected: bool,
    pub highlighted: bool,
    pub slot: SlotSpec<PickerAction>,
}

pub struct PickerSlots<'a> {
    pub trigger: SlotSpec<PickerAction>,
    pub content: Option<SlotSpec<PickerAction>>,
    pub items: Vec<PickerItemSlot<'a>>,
}

pub struct EnvPicker;

const LISTBOX_KEYS: &[Key] = &[
    Key::Up,
    Key::Down,
    Key::Home,
    Key::End,
    Key::Enter,
    Key::Escape,
];

impl Primitive for EnvPicker {
    const NAME: &'static str = "env-picker";

    type State = PickerState;
    type Options<'a> = PickerOptions<'a>;
    type Action = PickerAction;
    type Value = String;
    type Reason = PickerReason;
    type Slots<'a> = PickerSlots<'a>;

    fn step(
        state: &mut Self::State,
        opts: &Self::Options<'_>,
        action: Self::Action,
        source: Source,
    ) -> StepOutput<Self::Value, Self::Reason> {
        let popup = Popup::new(PopupPreset::Popover);
        let roving = RovingFocus::vertical().wrap(true).space_activates(true);
        let roving_items: Vec<RovingItem<'_>> = opts
            .items
            .iter()
            .map(|i| RovingItem::new(i.key, i.disabled))
            .collect();
        let trigger_key = format!("{}/trigger", opts.id);

        match action {
            PickerAction::Toggle => {
                if state.popup.is_open() {
                    state.typeahead.clear();
                    let fx = popup.close(&mut state.popup, &trigger_key, DismissReason::Toggle);
                    StepOutput::effects_only(fx)
                } else {
                    roving.sync_active(&mut state.roving, Some(&state.value), &roving_items);
                    let focus_item = state
                        .roving
                        .active
                        .as_ref()
                        .map(|k| format!("{}/item/{k}", opts.id));
                    let fx = popup.open(&mut state.popup, focus_item, source == Source::Keyboard);
                    StepOutput::effects_only(fx)
                }
            }
            PickerAction::Open => {
                roving.sync_active(&mut state.roving, Some(&state.value), &roving_items);
                let focus_item = state
                    .roving
                    .active
                    .as_ref()
                    .map(|k| format!("{}/item/{k}", opts.id));
                let fx = popup.open(&mut state.popup, focus_item, source == Source::Keyboard);
                StepOutput::effects_only(fx)
            }
            PickerAction::Close(reason) => {
                state.typeahead.clear();
                let fx = popup.close(&mut state.popup, &trigger_key, reason);
                StepOutput::effects_only(fx)
            }
            PickerAction::Hover(key) => {
                if opts.items.iter().any(|i| i.key == key && !i.disabled) {
                    state.roving.set_active(key);
                }
                StepOutput::effects_only(Effects::none())
            }
            PickerAction::Select(next, reason) => {
                let Some(item) = opts.items.iter().find(|i| i.key == next && !i.disabled) else {
                    return StepOutput::ignored();
                };
                let change = Change::new(state.value.clone(), next.clone(), reason, source);
                if let Err(by) = opts.policy.check(source) {
                    return StepOutput {
                        effects: Effects::one(UiEffect::AnnounceAssertive(format!(
                            "Blocked selecting {}: {by}",
                            item.label
                        ))),
                        change: ChangeOutcome::Blocked { change, by },
                        consumed: true,
                    };
                }
                let changed = state.value != next;
                state.value = next.clone();
                state.roving.set_active(&next);
                state.typeahead.clear();
                let dismiss_reason = if source == Source::Agent {
                    DismissReason::Agent
                } else {
                    DismissReason::Selection
                };
                let mut fx = popup.close(&mut state.popup, &trigger_key, dismiss_reason);
                fx.push(UiEffect::AnnouncePolite(format!(
                    "{} set to {}",
                    opts.label, item.label
                )));
                StepOutput {
                    effects: fx,
                    change: if changed {
                        ChangeOutcome::Accepted(change)
                    } else {
                        ChangeOutcome::Unchanged
                    },
                    consumed: true,
                }
            }
            PickerAction::KeyDown(ev) => {
                if ev.key == Key::Escape {
                    state.typeahead.clear();
                    let fx = popup.close(&mut state.popup, &trigger_key, DismissReason::Escape);
                    return StepOutput::effects_only(fx);
                }
                match roving.handle_key(&mut state.roving, &ev, &roving_items) {
                    RovingOutcome::Moved(key) => {
                        return StepOutput::effects_only(Effects::one(UiEffect::Focus {
                            key: format!("{}/item/{key}", opts.id),
                            ring: true,
                        }));
                    }
                    RovingOutcome::Activate(key) => {
                        return Self::step(
                            state,
                            opts,
                            PickerAction::Select(key, PickerReason::KeyboardActivate),
                            Source::Keyboard,
                        );
                    }
                    RovingOutcome::Ignored => {}
                }

                // Fall back to typeahead fuzzy matching.
                let ta_items: Vec<(&str, &str, bool)> = opts
                    .items
                    .iter()
                    .map(|i| (i.key, i.label, i.disabled))
                    .collect();
                if let Some(matched) = Typeahead::default().handle_key(&mut state.typeahead, &ev, &ta_items) {
                    state.roving.set_active(matched);
                    return StepOutput::effects_only(Effects::one(UiEffect::Focus {
                        key: format!("{}/item/{matched}", opts.id),
                        ring: true,
                    }));
                }

                StepOutput::ignored()
            }
        }
    }

    fn slots<'a>(state: &'a Self::State, opts: &Self::Options<'a>) -> Self::Slots<'a> {
        let trigger_key = format!("{}/trigger", opts.id);
        let content_key = format!("{}/content", opts.id);

        let roving_items: Vec<RovingItem<'_>> = opts
            .items
            .iter()
            .map(|i| RovingItem::new(i.key, i.disabled))
            .collect();

        let trigger = Slot::button(&trigger_key)
            .label(opts.label)
            .expanded(state.popup.is_open())
            .has_popup(HasPopup::Listbox)
            .controls(&content_key)
            .press(PickerAction::Toggle)
            .build();

        let content = state.popup.is_open().then(|| {
            Slot::listbox(&content_key)
                .label(opts.label)
                .orientation(Orientation::Vertical)
                .anchored(&trigger_key, Side::Bottom, Align::Start, 8.0)
                .modal(true)
                .focus_return(&trigger_key)
                .dismiss_on_escape(PickerAction::Close(DismissReason::Escape))
                .dismiss_on_outside_press(PickerAction::Close(DismissReason::OutsidePress))
                .keys(LISTBOX_KEYS)
                .on_key(|ev| Some(PickerAction::KeyDown(ev.clone())))
                .build()
        });

        let items = opts
            .items
            .iter()
            .map(|&item| {
                let selected = state.value == item.key;
                let highlighted = state.roving.is_active(item.key);
                let tab_stop = state
                    .roving
                    .is_tab_stop(item.key, Some(&state.value), &roving_items);
                let slot = Slot::option(format!("{}/item/{}", opts.id, item.key))
                    .label(item.label)
                    .disabled(item.disabled)
                    .focus(if item.disabled {
                        FocusMode::None
                    } else {
                        FocusMode::Roving { tab_stop }
                    })
                    .selected(selected)
                    .press(PickerAction::Select(
                        item.key.to_owned(),
                        PickerReason::ItemPress,
                    ))
                    .build();
                PickerItemSlot {
                    item,
                    selected,
                    highlighted,
                    slot,
                }
            })
            .collect();

        PickerSlots {
            trigger,
            content,
            items,
        }
    }

    fn agent_schema(state: &Self::State, opts: &Self::Options<'_>) -> AgentSchema {
        AgentSchema::new(opts.id, Self::NAME, opts.label)
            .value(state.value.clone())
            .open(state.popup.is_open())
            .closed_items(opts.items.iter().map(|i| AgentItem {
                value: i.key.to_owned(),
                label: i.label.to_owned(),
                disabled: i.disabled,
            }))
            .action(AgentAction::new("select").arg("value", "string"))
            .action(AgentAction::new("toggle"))
    }

    fn agent_invoke(
        id: &str,
        action: &str,
        args: &[Value],
    ) -> Result<Self::Action, AgentError> {
        match action {
            "toggle" => Ok(PickerAction::Toggle),
            "open" => Ok(PickerAction::Open),
            "close" => Ok(PickerAction::Close(DismissReason::Agent)),
            "select" => {
                let val = args
                    .first()
                    .and_then(Value::as_str)
                    .ok_or_else(|| AgentError::InvalidArgs {
                        component: id.to_owned(),
                        action: action.to_owned(),
                        message: "expected string arg `value`".into(),
                    })?;
                Ok(PickerAction::Select(val.to_owned(), PickerReason::Agent))
            }
            _ => Err(AgentError::UnknownAction {
                component: id.to_owned(),
                action: action.to_owned(),
            }),
        }
    }
}
