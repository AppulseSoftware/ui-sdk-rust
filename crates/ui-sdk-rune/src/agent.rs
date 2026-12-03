//! Semantic [`AgentBridge`] for Rune apps built on `ui-sdk-core`.
//!
//! Exposes `@ui-sdk`'s three core agent operations (`snapshot`, `query`, `act` batch) routed
//! through each primitive's `step()` with `Source::Agent` and full [`ChangePolicy`] enforcement.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ui_sdk_core::agent::{AgentError, AgentSchema, AgentSnapshot};
use ui_sdk_core::change::{ChangeOutcome, Source};
use ui_sdk_core::effect::{Effects, UiEffect};
use ui_sdk_core::Primitive;

use crate::SdkHost;

/// One step in a batch `act` call (mirrors `@ui-sdk/core/agent`'s `{ ref, action, args }`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActStep {
    #[serde(rename = "ref")]
    pub target: String,
    pub action: String,
    #[serde(default)]
    pub args: Vec<Value>,
}

/// Outcome of one step inside [`BatchActResult`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StepResult {
    #[serde(rename = "ref")]
    pub target: String,
    pub action: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Structured response from [`AgentBridge::act_batch`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BatchActResult {
    pub steps: Vec<StepResult>,
    pub snapshot: AgentSnapshot,
}

struct RegisteredPrimitive<S> {
    schema: Box<dyn Fn(&S) -> AgentSchema>,
    invoke: Box<dyn Fn(&mut S, &str, &[Value]) -> Result<Effects<UiEffect>, AgentError>>,
}

/// Registry of semantic primitives exposed to agents and MCP clients.
pub struct AgentBridge<S> {
    entries: Vec<RegisteredPrimitive<S>>,
}

impl<S> Default for AgentBridge<S> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}

impl<S: SdkHost + 'static> AgentBridge<S> {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Register a primitive `P` backed by app state `S`.
    pub fn register<P>(
        &mut self,
        id: impl Into<String>,
        read: impl Fn(&S) -> &P::State + 'static,
        write: impl Fn(&mut S) -> &mut P::State + 'static,
        options: impl Fn(&S) -> P::Options<'static> + 'static,
    ) where
        P: Primitive + 'static,
    {
        let id = id.into();
        let options_rc = std::rc::Rc::new(options);
        let opts_schema = std::rc::Rc::clone(&options_rc);

        let schema = Box::new(move |s: &S| {
            let opts = opts_schema(s);
            P::agent_schema(read(s), &opts)
        });

        let invoke = Box::new(move |s: &mut S, action: &str, args: &[Value]| {
            let act = P::agent_invoke(&id, action, args)?;
            let opts = options_rc(s);
            let out = P::step(write(s), &opts, act, Source::Agent);
            match out.change {
                ChangeOutcome::Accepted(c) if c.committed => {
                    s.change_log_mut().push_accepted(
                        P::NAME,
                        &id,
                        format!("{} → {}", c.previous, c.value),
                        c.reason.to_string(),
                        Source::Agent,
                    );
                    Ok(out.effects)
                }
                ChangeOutcome::Blocked { change, by } => {
                    s.change_log_mut().push_blocked(
                        P::NAME,
                        &id,
                        format!("{} ↛ {}", change.previous, change.value),
                        change.reason.to_string(),
                        Source::Agent,
                        by,
                    );
                    Err(AgentError::Blocked {
                        component: id.clone(),
                        reason: by.to_owned(),
                    })
                }
                _ => Ok(out.effects),
            }
        });

        self.entries.push(RegisteredPrimitive { schema, invoke });
    }

    /// Capture the current semantic snapshot of all registered primitives.
    pub fn snapshot(&self, state: &S) -> AgentSnapshot {
        AgentSnapshot {
            components: self.entries.iter().map(|e| (e.schema)(state)).collect(),
        }
    }

    /// Inspect a single registered primitive by `ref` id or accessible `label`.
    pub fn query(&self, state: &S, ref_or_label: &str) -> Result<AgentSchema, AgentError> {
        let needle = ref_or_label.to_ascii_lowercase();
        for e in &self.entries {
            let s = (e.schema)(state);
            if s.id == ref_or_label || s.label.to_ascii_lowercase() == needle {
                return Ok(s);
            }
        }
        Err(AgentError::ComponentNotFound(ref_or_label.to_owned()))
    }

    /// Invoke a single typed action on a primitive identified by `ref` or `label`.
    pub fn act(
        &self,
        state: &mut S,
        ref_or_label: &str,
        action: &str,
        args: &[Value],
    ) -> Result<Effects<UiEffect>, AgentError> {
        let needle = ref_or_label.to_ascii_lowercase();
        let idx = self
            .entries
            .iter()
            .position(|e| {
                let s = (e.schema)(state);
                s.id == ref_or_label || s.label.to_ascii_lowercase() == needle
            })
            .ok_or_else(|| AgentError::ComponentNotFound(ref_or_label.to_owned()))?;
        (self.entries[idx].invoke)(state, action, args)
    }

    /// Execute a multi-step batch of agent actions in one turn, collecting per-step outcomes
    /// and returning all emitted [`UiEffect`]s plus the updated [`AgentSnapshot`].
    pub fn act_batch(
        &self,
        state: &mut S,
        steps: &[ActStep],
    ) -> (BatchActResult, Effects<UiEffect>) {
        let mut all_fx = Effects::none();
        let mut results = Vec::with_capacity(steps.len());

        for step in steps {
            match self.act(state, &step.target, &step.action, &step.args) {
                Ok(fx) => {
                    all_fx.extend(fx);
                    let new_val = self.query(state, &step.target).ok().and_then(|s| s.value);
                    results.push(StepResult {
                        target: step.target.clone(),
                        action: step.action.clone(),
                        status: "ok".into(),
                        value: new_val,
                        error: None,
                    });
                }
                Err(AgentError::Blocked { reason, .. }) => {
                    results.push(StepResult {
                        target: step.target.clone(),
                        action: step.action.clone(),
                        status: "blocked".into(),
                        value: None,
                        error: Some(reason),
                    });
                }
                Err(err) => {
                    results.push(StepResult {
                        target: step.target.clone(),
                        action: step.action.clone(),
                        status: "error".into(),
                        value: None,
                        error: Some(err.to_string()),
                    });
                }
            }
        }

        let snapshot = self.snapshot(state);
        (
            BatchActResult {
                steps: results,
                snapshot,
            },
            all_fx,
        )
    }
}
