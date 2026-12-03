//! `ScrubSlider` primitive: composes `Scrub` / `Commit` behavior with Escape-to-cancel rollback.

use serde_json::Value;

use crate::agent::{AgentAction, AgentError, AgentSchema};
use crate::behaviors::{Scrub, ScrubOutcome, ScrubState};
use crate::change::{Change, ChangeOutcome, ChangePolicy, Source};
use crate::effect::{Effects, UiEffect};
use crate::input::{Key, KeyEvent};
use crate::slot::{Orientation, Slot, SlotSpec};
use crate::{Primitive, StepOutput};

#[derive(Clone, Debug, PartialEq)]
pub struct SliderState {
    pub scrub: ScrubState,
}

impl SliderState {
    pub const fn new(initial: f64) -> Self {
        Self {
            scrub: ScrubState::new(initial),
        }
    }

    pub const fn value(&self) -> f64 {
        self.scrub.value
    }

    pub const fn is_scrubbing(&self) -> bool {
        self.scrub.is_scrubbing()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SliderReason {
    ScrubDraft,
    ScrubCommit,
    ScrubCancel,
    KeyboardStep,
    Agent,
}

impl std::fmt::Display for SliderReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::ScrubDraft => "scrub-draft",
            Self::ScrubCommit => "scrub-commit",
            Self::ScrubCancel => "scrub-cancel",
            Self::KeyboardStep => "keyboard-step",
            Self::Agent => "agent",
        })
    }
}

#[derive(Clone, Debug)]
pub enum SliderAction {
    DragFraction { fraction: f32, fine: bool },
    CommitDrag,
    CancelDrag,
    SetValue(f64, SliderReason),
    KeyDown(KeyEvent),
}

#[derive(Clone, Copy, Debug)]
pub struct SliderOptions<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub unit: &'a str,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub policy: ChangePolicy,
}

pub struct SliderSlots {
    pub track: SlotSpec<SliderAction>,
    pub fraction: f32,
    pub value: f64,
    pub scrubbing: bool,
}

pub struct ScrubSlider;

const SLIDER_KEYS: &[Key] = &[
    Key::Left,
    Key::Right,
    Key::Up,
    Key::Down,
    Key::PageUp,
    Key::PageDown,
    Key::Home,
    Key::End,
    Key::Escape,
];

impl Primitive for ScrubSlider {
    const NAME: &'static str = "scrub-slider";

    type State = SliderState;
    type Options<'a> = SliderOptions<'a>;
    type Action = SliderAction;
    type Value = f64;
    type Reason = SliderReason;
    type Slots<'a> = SliderSlots;

    fn step(
        state: &mut Self::State,
        opts: &Self::Options<'_>,
        action: Self::Action,
        source: Source,
    ) -> StepOutput<Self::Value, Self::Reason> {
        let scrub = Scrub::new(opts.min, opts.max, opts.step);

        match action {
            SliderAction::DragFraction { fraction, fine } => {
                if let Err(by) = opts.policy.check(source) {
                    let target = scrub.value_from_fraction(fraction, fine);
                    return StepOutput {
                        effects: Effects::none(),
                        change: ChangeOutcome::Blocked {
                            change: Change::draft(state.value(), target, SliderReason::ScrubDraft, source),
                            by,
                        },
                        consumed: true,
                    };
                }
                match scrub.begin_or_update_drag(&mut state.scrub, fraction, fine) {
                    ScrubOutcome::Draft { previous, value } => StepOutput {
                        effects: Effects::none(),
                        change: ChangeOutcome::Accepted(Change::draft(
                            previous,
                            value,
                            SliderReason::ScrubDraft,
                            source,
                        )),
                        consumed: true,
                    },
                    _ => StepOutput::effects_only(Effects::none()),
                }
            }
            SliderAction::CommitDrag => match scrub.commit_drag(&mut state.scrub) {
                ScrubOutcome::Committed { previous, value } => StepOutput {
                    effects: Effects::one(UiEffect::AnnouncePolite(format!(
                        "{}: {:.0}{}",
                        opts.label, value, opts.unit
                    ))),
                    change: ChangeOutcome::Accepted(Change::new(
                        previous,
                        value,
                        SliderReason::ScrubCommit,
                        source,
                    )),
                    consumed: true,
                },
                _ => StepOutput::effects_only(Effects::none()),
            },
            SliderAction::CancelDrag => match scrub.cancel_drag(&mut state.scrub) {
                ScrubOutcome::Cancelled { restored } => StepOutput {
                    effects: Effects::one(UiEffect::AnnouncePolite(format!(
                        "{} restored to {:.0}{}",
                        opts.label, restored, opts.unit
                    ))),
                    change: ChangeOutcome::Accepted(Change::new(
                        restored,
                        restored,
                        SliderReason::ScrubCancel,
                        source,
                    )),
                    consumed: true,
                },
                _ => StepOutput::ignored(),
            },
            SliderAction::SetValue(raw, reason) => {
                let target = scrub.clamp_snap(raw, false);
                let change = Change::new(state.value(), target, reason, source);
                if let Err(by) = opts.policy.check(source) {
                    return StepOutput {
                        effects: Effects::one(UiEffect::AnnounceAssertive(format!(
                            "{} change blocked: {by}",
                            opts.label
                        ))),
                        change: ChangeOutcome::Blocked { change, by },
                        consumed: true,
                    };
                }
                match scrub.set_direct(&mut state.scrub, target) {
                    ScrubOutcome::Committed { .. } => StepOutput {
                        effects: Effects::one(UiEffect::AnnouncePolite(format!(
                            "{} set to {:.0}{}",
                            opts.label, target, opts.unit
                        ))),
                        change: ChangeOutcome::Accepted(change),
                        consumed: true,
                    },
                    _ => StepOutput::effects_only(Effects::none()),
                }
            }
            SliderAction::KeyDown(ev) => {
                if let Err(by) = opts.policy.check(source) {
                    return StepOutput {
                        effects: Effects::none(),
                        change: ChangeOutcome::Blocked {
                            change: Change::new(
                                state.value(),
                                state.value(),
                                SliderReason::KeyboardStep,
                                source,
                            ),
                            by,
                        },
                        consumed: true,
                    };
                }
                match scrub.handle_key(&mut state.scrub, &ev) {
                    ScrubOutcome::Committed { previous, value } => StepOutput {
                        effects: Effects::none(),
                        change: ChangeOutcome::Accepted(Change::new(
                            previous,
                            value,
                            SliderReason::KeyboardStep,
                            Source::Keyboard,
                        )),
                        consumed: true,
                    },
                    ScrubOutcome::Cancelled { restored } => StepOutput {
                        effects: Effects::none(),
                        change: ChangeOutcome::Accepted(Change::new(
                            restored,
                            restored,
                            SliderReason::ScrubCancel,
                            Source::Keyboard,
                        )),
                        consumed: true,
                    },
                    _ => StepOutput::ignored(),
                }
            }
        }
    }

    fn slots<'a>(state: &'a Self::State, opts: &Self::Options<'a>) -> Self::Slots<'a> {
        let scrub = Scrub::new(opts.min, opts.max, opts.step);
        let track = Slot::slider(format!("{}/track", opts.id))
            .label(opts.label)
            .orientation(Orientation::Horizontal)
            .keys(SLIDER_KEYS)
            .range(state.value(), opts.min, opts.max, opts.step)
            .on_key(|ev| Some(SliderAction::KeyDown(ev.clone())))
            .build();
        SliderSlots {
            track,
            fraction: scrub.fraction(state.value()),
            value: state.value(),
            scrubbing: state.is_scrubbing(),
        }
    }

    fn agent_schema(state: &Self::State, opts: &Self::Options<'_>) -> AgentSchema {
        AgentSchema::new(opts.id, Self::NAME, opts.label)
            .value(state.value())
            .action(AgentAction::new("setValue").arg("value", "number"))
    }

    fn agent_invoke(
        id: &str,
        action: &str,
        args: &[Value],
    ) -> Result<Self::Action, AgentError> {
        match action {
            "setValue" | "set" => {
                let v = args
                    .first()
                    .and_then(Value::as_f64)
                    .ok_or_else(|| AgentError::InvalidArgs {
                        component: id.to_owned(),
                        action: action.to_owned(),
                        message: "expected numeric arg `value`".into(),
                    })?;
                Ok(SliderAction::SetValue(v, SliderReason::Agent))
            }
            _ => Err(AgentError::UnknownAction {
                component: id.to_owned(),
                action: action.to_owned(),
            }),
        }
    }
}
