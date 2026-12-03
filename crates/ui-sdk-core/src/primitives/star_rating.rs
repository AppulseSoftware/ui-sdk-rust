//! `StarRating` primitive: bidirectional `RovingFocus` radio group (mirroring `@ui-sdk/core`'s
//! Compose Behaviors star rating example).

use serde_json::Value;

use crate::agent::{AgentAction, AgentError, AgentSchema};
use crate::behaviors::{RovingFocus, RovingItem, RovingOutcome, RovingState};
use crate::change::{Change, ChangeOutcome, ChangePolicy, Source};
use crate::effect::{Effects, UiEffect};
use crate::input::{Key, KeyEvent};
use crate::slot::{FocusMode, Orientation, Slot, SlotSpec};
use crate::{Primitive, StepOutput};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RatingState {
    pub value: u8,
    pub roving: RovingState,
}

impl RatingState {
    pub fn new(initial: u8) -> Self {
        let v = initial.clamp(1, 5);
        Self {
            value: v,
            roving: RovingState {
                active: Some(v.to_string()),
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RatingReason {
    StarPress,
    ArrowNav,
    Agent,
}

impl std::fmt::Display for RatingReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::StarPress => "star-press",
            Self::ArrowNav => "arrow-nav",
            Self::Agent => "agent",
        })
    }
}

#[derive(Clone, Debug)]
pub enum RatingAction {
    Rate(u8, RatingReason),
    KeyDown(KeyEvent),
}

#[derive(Clone, Copy, Debug)]
pub struct RatingOptions<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub policy: ChangePolicy,
}

pub struct RatingStarSlot {
    pub star: u8,
    pub filled: bool,
    pub checked: bool,
    pub slot: SlotSpec<RatingAction>,
}

pub struct RatingSlots {
    pub group: SlotSpec<RatingAction>,
    pub stars: Vec<RatingStarSlot>,
}

pub struct StarRating;

const STAR_KEYS: [&str; 5] = ["1", "2", "3", "4", "5"];
const RATING_KEYS: &[Key] = &[
    Key::Left,
    Key::Right,
    Key::Up,
    Key::Down,
    Key::Home,
    Key::End,
];

impl Primitive for StarRating {
    const NAME: &'static str = "star-rating";

    type State = RatingState;
    type Options<'a> = RatingOptions<'a>;
    type Action = RatingAction;
    type Value = u8;
    type Reason = RatingReason;
    type Slots<'a> = RatingSlots;

    fn step(
        state: &mut Self::State,
        opts: &Self::Options<'_>,
        action: Self::Action,
        source: Source,
    ) -> StepOutput<Self::Value, Self::Reason> {
        let roving = RovingFocus::both().wrap(true);
        let items: Vec<RovingItem<'_>> = STAR_KEYS.iter().map(|k| RovingItem::enabled(k)).collect();

        match action {
            RatingAction::Rate(next, reason) => {
                let next = next.clamp(1, 5);
                let change = Change::new(state.value, next, reason, source);
                if let Err(by) = opts.policy.check(source) {
                    return StepOutput {
                        effects: Effects::one(UiEffect::AnnounceAssertive(format!(
                            "Rating change blocked: {by}"
                        ))),
                        change: ChangeOutcome::Blocked { change, by },
                        consumed: true,
                    };
                }
                let changed = state.value != next;
                state.value = next;
                state.roving.set_active(next.to_string());
                StepOutput {
                    effects: Effects::one(UiEffect::AnnouncePolite(format!(
                        "{}: {next} of 5 stars",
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
            RatingAction::KeyDown(ev) => {
                let current_key = state.value.to_string();
                roving.sync_active(&mut state.roving, Some(&current_key), &items);
                match roving.handle_key(&mut state.roving, &ev, &items) {
                    RovingOutcome::Moved(k) | RovingOutcome::Activate(k) => {
                        let n: u8 = k.parse().unwrap_or(1);
                        let mut out = Self::step(
                            state,
                            opts,
                            RatingAction::Rate(n, RatingReason::ArrowNav),
                            Source::Keyboard,
                        );
                        out.effects.push(UiEffect::Focus {
                            key: format!("{}/star/{n}", opts.id),
                            ring: true,
                        });
                        out
                    }
                    RovingOutcome::Ignored => StepOutput::ignored(),
                }
            }
        }
    }

    fn slots<'a>(state: &'a Self::State, opts: &Self::Options<'a>) -> Self::Slots<'a> {
        let items: Vec<RovingItem<'_>> = STAR_KEYS.iter().map(|k| RovingItem::enabled(k)).collect();
        let current_key = state.value.to_string();

        let group = Slot::radiogroup(format!("{}/group", opts.id))
            .label(opts.label)
            .orientation(Orientation::Horizontal)
            .keys(RATING_KEYS)
            .on_key(|ev| Some(RatingAction::KeyDown(ev.clone())))
            .build();

        let stars = (1u8..=5)
            .map(|n| {
                let key_str = STAR_KEYS[(n - 1) as usize];
                let checked = state.value == n;
                let filled = n <= state.value;
                let tab_stop = state
                    .roving
                    .is_tab_stop(key_str, Some(&current_key), &items);
                let slot = Slot::radio(format!("{}/star/{n}", opts.id))
                    .label(format!("{n} star{}", if n == 1 { "" } else { "s" }))
                    .focus(FocusMode::Roving { tab_stop })
                    .checked(checked)
                    .press(RatingAction::Rate(n, RatingReason::StarPress))
                    .build();
                RatingStarSlot {
                    star: n,
                    filled,
                    checked,
                    slot,
                }
            })
            .collect();

        RatingSlots { group, stars }
    }

    fn agent_schema(state: &Self::State, opts: &Self::Options<'_>) -> AgentSchema {
        AgentSchema::new(opts.id, Self::NAME, opts.label)
            .value(state.value)
            .action(AgentAction::new("rate").arg("stars", "number(1..=5)"))
    }

    fn agent_invoke(
        id: &str,
        action: &str,
        args: &[Value],
    ) -> Result<Self::Action, AgentError> {
        match action {
            "rate" | "setValue" => {
                let n = args
                    .first()
                    .and_then(Value::as_u64)
                    .ok_or_else(|| AgentError::InvalidArgs {
                        component: id.to_owned(),
                        action: action.to_owned(),
                        message: "expected integer arg `stars` (1..=5)".into(),
                    })?;
                Ok(RatingAction::Rate(n.clamp(1, 5) as u8, RatingReason::Agent))
            }
            _ => Err(AgentError::UnknownAction {
                component: id.to_owned(),
                action: action.to_owned(),
            }),
        }
    }
}
