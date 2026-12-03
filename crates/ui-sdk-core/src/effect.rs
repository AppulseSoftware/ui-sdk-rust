//! Pure side-effect descriptors emitted by behavior and primitive transitions.
//!
//! Mirrors `rune_core::machine::Effects` (inline up to 2 effects, zero allocation in the common case)
//! so renderer adapters can execute focus moves, announcements, and timers cleanly on `Tx`.

/// A fencing token for timers or async work so stale completions are ignored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Attempt(pub u32);

/// Monotonic generator of [`Attempt`] tokens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seq(u32);

impl Seq {
    pub fn next(&mut self) -> Attempt {
        self.0 = self.0.wrapping_add(1);
        Attempt(self.0)
    }

    pub fn current(self) -> Attempt {
        Attempt(self.0)
    }
}

/// Ordered side effects returned by a pure state transition.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Effects<E> {
    #[default]
    None,
    One(E),
    Two(E, E),
    Many(Vec<E>),
}

impl<E> Effects<E> {
    pub const fn none() -> Self {
        Self::None
    }

    pub const fn one(e: E) -> Self {
        Self::One(e)
    }

    pub const fn two(a: E, b: E) -> Self {
        Self::Two(a, b)
    }

    pub fn is_empty(&self) -> bool {
        match self {
            Self::None => true,
            Self::Many(v) => v.is_empty(),
            Self::One(_) | Self::Two(..) => false,
        }
    }

    pub fn push(&mut self, e: E) {
        *self = match std::mem::take(self) {
            Self::None => Self::One(e),
            Self::One(a) => Self::Two(a, e),
            Self::Two(a, b) => Self::Many(vec![a, b, e]),
            Self::Many(mut v) => {
                v.push(e);
                Self::Many(v)
            }
        };
    }

    pub fn iter(&self) -> std::vec::IntoIter<&E> {
        match self {
            Self::None => Vec::new().into_iter(),
            Self::One(a) => vec![a].into_iter(),
            Self::Two(a, b) => vec![a, b].into_iter(),
            Self::Many(v) => v.iter().collect::<Vec<_>>().into_iter(),
        }
    }
}

impl<E> IntoIterator for Effects<E> {
    type Item = E;
    type IntoIter = std::vec::IntoIter<E>;

    fn into_iter(self) -> Self::IntoIter {
        match self {
            Self::None => Vec::new().into_iter(),
            Self::One(a) => vec![a].into_iter(),
            Self::Two(a, b) => vec![a, b].into_iter(),
            Self::Many(v) => v.into_iter(),
        }
    }
}

impl<E> Extend<E> for Effects<E> {
    fn extend<I: IntoIterator<Item = E>>(&mut self, iter: I) {
        for e in iter {
            self.push(e);
        }
    }
}

/// Renderer-agnostic UI side effects produced by primitives and behaviors.
#[derive(Clone, Debug, PartialEq)]
pub enum UiEffect {
    /// Move keyboard focus to the element with `key`. `ring` requests `:focus-visible`.
    Focus { key: String, ring: bool },
    /// Move focus to `key` as soon as it mounts (e.g., an opening popup's first option).
    FocusWhenShown { key: String, ring: bool },
    /// Return focus to a trigger when a popup/dialog dismisses.
    ReturnFocus { key: String, ring: bool },
    /// Drop keyboard focus.
    Blur,
    /// Polite screen-reader announcement (`aria-live="polite"`).
    AnnouncePolite(String),
    /// Assertive screen-reader announcement (`aria-live="assertive"`).
    AnnounceAssertive(String),
    /// Schedule a wake after `delay_secs` tagged with `attempt`.
    WakeAfter { attempt: Attempt, delay_secs: f64 },
}
