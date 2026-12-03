//! `ui-sdk-core`: framework-free behavioral UI primitives for Rust.
//!
//! Inspired by Vercel Labs' `@ui-sdk/core`, adapted to Rust's value-owned state and typestate
//! compile-time WAI-ARIA contracts:
//!
//! - Composable behaviors (`RovingFocus`, `Popup`, `Typeahead`, `fuzzy_score`, `Scrub`)
//! - Typestate `Slot` builders enforcing required ARIA attributes, focus modes, and key handlers
//! - Structured `Change` pipeline with `Source` (`Pointer`, `Keyboard`, `Agent`, `Programmatic`)
//!   and policy guards
//! - First-class `AgentSchema` / `agent_invoke` semantic bridge

pub mod agent;
pub mod behaviors;
pub mod change;
pub mod effect;
pub mod input;
pub mod primitives;
pub mod slot;

use agent::{AgentError, AgentSchema};
use change::{ChangeOutcome, Source};
use effect::{Effects, UiEffect};
use serde_json::Value;

/// Result of advancing a [`Primitive`] by one action.
#[derive(Clone, Debug)]
pub struct StepOutput<V, R> {
    pub effects: Effects<UiEffect>,
    pub change: ChangeOutcome<V, R>,
    pub consumed: bool,
}

impl<V, R> StepOutput<V, R> {
    pub fn ignored() -> Self {
        Self {
            effects: Effects::none(),
            change: ChangeOutcome::Unchanged,
            consumed: false,
        }
    }

    pub fn effects_only(effects: Effects<UiEffect>) -> Self {
        Self {
            effects,
            change: ChangeOutcome::Unchanged,
            consumed: true,
        }
    }
}

/// A framework-free behavioral UI primitive.
///
/// Write a primitive once here; any renderer adapter (`ui-sdk-rune`, `ui-sdk-ratatui`, etc.)
/// binds its typed [`Self::Slots`] and executes its [`UiEffect`]s.
pub trait Primitive {
    const NAME: &'static str;

    type State;
    type Options<'a>;
    type Action: Clone + 'static;
    type Value: Clone + std::fmt::Display;
    type Reason: Clone + std::fmt::Display;
    type Slots<'a>;

    fn step(
        state: &mut Self::State,
        opts: &Self::Options<'_>,
        action: Self::Action,
        source: Source,
    ) -> StepOutput<Self::Value, Self::Reason>;

    fn slots<'a>(state: &'a Self::State, opts: &Self::Options<'a>) -> Self::Slots<'a>;

    fn agent_schema(state: &Self::State, opts: &Self::Options<'_>) -> AgentSchema;

    fn agent_invoke(
        id: &str,
        action: &str,
        args: &[Value],
    ) -> Result<Self::Action, AgentError>;
}
