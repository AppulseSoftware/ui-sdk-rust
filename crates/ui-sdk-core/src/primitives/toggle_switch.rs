//! `ToggleSwitch` primitive: WAI-ARIA `switch` with `ChangePolicy` & Agent Bridge support.

use serde_json::Value;

use crate::agent::{AgentAction, AgentError, AgentSchema};
use crate::change::{Change, ChangeOutcome, ChangePolicy, Source};
use crate::effect::{Effects, UiEffect};
use crate::slot::{Slot, SlotSpec};
use crate::{Primitive, StepOutput};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SwitchState {
    pub checked: bool,
}

impl SwitchState {
    pub const fn new(checked: bool) -> Self {
        Self { checked }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SwitchReason {
    Press,
    Agent,
}

impl std::fmt::Display for SwitchReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Press => "press",
            Self::Agent => "agent",
        })
    }
}

#[derive(Clone, Debug)]
pub enum SwitchAction {
    Toggle,
    Set(bool, SwitchReason),
}

#[derive(Clone, Copy, Debug)]
pub struct SwitchOptions<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub description: Option<&'a str>,
    pub disabled: bool,
    pub policy: ChangePolicy,
}

pub struct SwitchSlots {
    pub root: SlotSpec<SwitchAction>,
    pub checked: bool,
}

pub struct ToggleSwitch;

impl Primitive for ToggleSwitch {
    const NAME: &'static str = "toggle-switch";

    type State = SwitchState;
    type Options<'a> = SwitchOptions<'a>;
    type Action = SwitchAction;
    type Value = bool;
    type Reason = SwitchReason;
    type Slots<'a> = SwitchSlots;

    fn step(
        state: &mut Self::State,
        opts: &Self::Options<'_>,
        action: Self::Action,
        source: Source,
    ) -> StepOutput<Self::Value, Self::Reason> {
        if opts.disabled {
            return StepOutput::ignored();
        }
        let (next, reason) = match action {
            SwitchAction::Toggle => (
                !state.checked,
                if source == Source::Agent {
                    SwitchReason::Agent
                } else {
                    SwitchReason::Press
                },
            ),
            SwitchAction::Set(v, r) => (v, r),
        };
        let change = Change::new(state.checked, next, reason, source);
        if let Err(by) = opts.policy.check(source) {
            return StepOutput {
                effects: Effects::one(UiEffect::AnnounceAssertive(format!(
                    "{} blocked: {by}",
                    opts.label
                ))),
                change: ChangeOutcome::Blocked { change, by },
                consumed: true,
            };
        }
        let changed = state.checked != next;
        state.checked = next;
        StepOutput {
            effects: Effects::one(UiEffect::AnnouncePolite(format!(
                "{} {}",
                opts.label,
                if next { "enabled" } else { "disabled" }
            ))),
            change: if changed {
                ChangeOutcome::Accepted(change)
            } else {
                ChangeOutcome::Unchanged
            },
            consumed: true,
        }
    }

    fn slots<'a>(state: &'a Self::State, opts: &Self::Options<'a>) -> Self::Slots<'a> {
        let mut builder = Slot::switch(opts.id)
            .label(opts.label)
            .disabled(opts.disabled)
            .checked(state.checked)
            .press(SwitchAction::Toggle);
        if let Some(desc) = opts.description {
            builder = builder.description(desc);
        }
        SwitchSlots {
            root: builder.build(),
            checked: state.checked,
        }
    }

    fn agent_schema(state: &Self::State, opts: &Self::Options<'_>) -> AgentSchema {
        AgentSchema::new(opts.id, Self::NAME, opts.label)
            .value(state.checked)
            .action(AgentAction::new("toggle"))
            .action(AgentAction::new("set").arg("checked", "boolean"))
    }

    fn agent_invoke(
        id: &str,
        action: &str,
        args: &[Value],
    ) -> Result<Self::Action, AgentError> {
        match action {
            "toggle" => Ok(SwitchAction::Toggle),
            "set" | "setChecked" => {
                let b = args
                    .first()
                    .and_then(Value::as_bool)
                    .ok_or_else(|| AgentError::InvalidArgs {
                        component: id.to_owned(),
                        action: action.to_owned(),
                        message: "expected boolean arg `checked`".into(),
                    })?;
                Ok(SwitchAction::Set(b, SwitchReason::Agent))
            }
            _ => Err(AgentError::UnknownAction {
                component: id.to_owned(),
                action: action.to_owned(),
            }),
        }
    }
}
