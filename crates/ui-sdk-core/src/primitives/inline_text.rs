//! `InlineText` primitive: composes `InlineEdit` with `ChangePolicy` and Agent `setValue`.

use serde_json::Value;

use crate::agent::{AgentAction, AgentError, AgentSchema};
use crate::behaviors::{InlineEdit, InlineEditOutcome, InlineEditState};
use crate::change::{Change, ChangeOutcome, ChangePolicy, Source};
use crate::effect::{Effects, UiEffect};
use crate::slot::{Slot, SlotSpec};
use crate::{Primitive, StepOutput};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InlineTextReason {
    EditCommit,
    EditCancel,
    Agent,
}

impl std::fmt::Display for InlineTextReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::EditCommit => "edit-commit",
            Self::EditCancel => "edit-cancel",
            Self::Agent => "agent",
        })
    }
}

#[derive(Clone, Debug)]
pub enum InlineTextAction {
    StartEdit,
    UpdateDraft(String),
    Commit,
    Cancel,
    SetValue(String),
}

#[derive(Clone, Copy, Debug)]
pub struct InlineTextOptions<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub policy: ChangePolicy,
}

pub struct InlineTextSlots {
    pub display_trigger: SlotSpec<InlineTextAction>,
    pub editing: bool,
}

pub struct InlineText;

impl Primitive for InlineText {
    const NAME: &'static str = "inline-text";

    type State = InlineEditState;
    type Options<'a> = InlineTextOptions<'a>;
    type Action = InlineTextAction;
    type Value = String;
    type Reason = InlineTextReason;
    type Slots<'a> = InlineTextSlots;

    fn step(
        state: &mut Self::State,
        opts: &Self::Options<'_>,
        action: Self::Action,
        source: Source,
    ) -> StepOutput<Self::Value, Self::Reason> {
        let editor = InlineEdit { allow_empty: false };

        match action {
            InlineTextAction::StartEdit => {
                editor.start(state);
                StepOutput::effects_only(Effects::one(UiEffect::FocusWhenShown {
                    key: format!("{}/input", opts.id),
                    ring: true,
                }))
            }
            InlineTextAction::UpdateDraft(d) => {
                editor.set_draft(state, d);
                StepOutput::effects_only(Effects::none())
            }
            InlineTextAction::Commit => match editor.commit(state) {
                InlineEditOutcome::Committed { previous, value } => StepOutput {
                    effects: Effects::two(
                        UiEffect::ReturnFocus {
                            key: format!("{}/trigger", opts.id),
                            ring: true,
                        },
                        UiEffect::AnnouncePolite(format!("{} renamed to {value}", opts.label)),
                    ),
                    change: ChangeOutcome::Accepted(Change::new(
                        previous,
                        value,
                        InlineTextReason::EditCommit,
                        source,
                    )),
                    consumed: true,
                },
                _ => StepOutput::effects_only(Effects::one(UiEffect::ReturnFocus {
                    key: format!("{}/trigger", opts.id),
                    ring: true,
                })),
            },
            InlineTextAction::Cancel => {
                editor.cancel(state);
                StepOutput::effects_only(Effects::one(UiEffect::ReturnFocus {
                    key: format!("{}/trigger", opts.id),
                    ring: true,
                }))
            }
            InlineTextAction::SetValue(next) => {
                let next = next.trim().to_owned();
                if next.is_empty() {
                    return StepOutput::ignored();
                }
                let change = Change::new(state.value.clone(), next.clone(), InlineTextReason::Agent, source);
                if let Err(by) = opts.policy.check(source) {
                    return StepOutput {
                        effects: Effects::one(UiEffect::AnnounceAssertive(format!(
                            "{} rename blocked: {by}",
                            opts.label
                        ))),
                        change: ChangeOutcome::Blocked { change, by },
                        consumed: true,
                    };
                }
                let changed = state.value != next;
                state.value = next.clone();
                state.phase = crate::behaviors::InlineEditPhase::Viewing;
                StepOutput {
                    effects: Effects::one(UiEffect::AnnouncePolite(format!(
                        "{} set to {next}",
                        opts.label
                    ))),
                    change: if changed {
                        ChangeOutcome::Accepted(change)
                    } else {
                        ChangeOutcome::Unchanged
                    },
                    consumed: true,
                }
            }
        }
    }

    fn slots<'a>(state: &'a Self::State, opts: &Self::Options<'a>) -> Self::Slots<'a> {
        let display_trigger = Slot::button(format!("{}/trigger", opts.id))
            .label(format!("Edit {}", opts.label))
            .press(InlineTextAction::StartEdit)
            .build();
        InlineTextSlots {
            display_trigger,
            editing: state.is_editing(),
        }
    }

    fn agent_schema(state: &Self::State, opts: &Self::Options<'_>) -> AgentSchema {
        AgentSchema::new(opts.id, Self::NAME, opts.label)
            .value(state.value.clone())
            .action(AgentAction::new("setValue").arg("value", "string"))
    }

    fn agent_invoke(
        id: &str,
        action: &str,
        args: &[Value],
    ) -> Result<Self::Action, AgentError> {
        match action {
            "setValue" | "rename" => {
                let v = args
                    .first()
                    .and_then(Value::as_str)
                    .ok_or_else(|| AgentError::InvalidArgs {
                        component: id.to_owned(),
                        action: action.to_owned(),
                        message: "expected string arg `value`".into(),
                    })?;
                Ok(InlineTextAction::SetValue(v.to_owned()))
            }
            _ => Err(AgentError::UnknownAction {
                component: id.to_owned(),
                action: action.to_owned(),
            }),
        }
    }
}
