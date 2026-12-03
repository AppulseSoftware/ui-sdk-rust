//! Structured change pipeline: every state mutation records its value, previous value,
//! semantic reason, and input source (`Pointer`, `Keyboard`, `Agent`, `Programmatic`),
//! and can be intercepted or blocked by a policy guard.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Who initiated a state change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    Pointer,
    Keyboard,
    Agent,
    Programmatic,
}

impl Source {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pointer => "pointer",
            Self::Keyboard => "keyboard",
            Self::Agent => "agent",
            Self::Programmatic => "programmatic",
        }
    }
}

/// A typed candidate or accepted state transition.
#[derive(Clone, Debug, PartialEq)]
pub struct Change<T, R> {
    pub previous: T,
    pub value: T,
    pub reason: R,
    pub source: Source,
    /// `false` during live drag/scrub previews; `true` when the user commits.
    pub committed: bool,
}

impl<T, R> Change<T, R> {
    pub fn new(previous: T, value: T, reason: R, source: Source) -> Self {
        Self {
            previous,
            value,
            reason,
            source,
            committed: true,
        }
    }

    pub fn draft(previous: T, value: T, reason: R, source: Source) -> Self {
        Self {
            previous,
            value,
            reason,
            source,
            committed: false,
        }
    }
}

/// Result of passing a change through an optional guard / policy.
#[derive(Clone, Debug, PartialEq)]
pub enum ChangeOutcome<T, R> {
    Accepted(Change<T, R>),
    Blocked {
        change: Change<T, R>,
        by: &'static str,
    },
    Unchanged,
}

/// Policy hook that can approve or refuse changes (e.g. disabling `Source::Agent` mutations).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChangePolicy {
    pub allow_agent: bool,
    pub read_only: bool,
}

impl ChangePolicy {
    pub const fn allow_all() -> Self {
        Self {
            allow_agent: true,
            read_only: false,
        }
    }

    pub const fn human_only() -> Self {
        Self {
            allow_agent: false,
            read_only: false,
        }
    }

    pub fn check(&self, source: Source) -> Result<(), &'static str> {
        if self.read_only {
            return Err("read-only");
        }
        if source == Source::Agent && !self.allow_agent {
            return Err("agent-autonomy-disabled");
        }
        Ok(())
    }
}

/// Type-erased audit entry displayed in devtools / Agent Inspector.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeRecord {
    pub seq: u64,
    pub primitive: String,
    pub component_id: String,
    pub summary: String,
    pub reason: String,
    pub source: Source,
    pub accepted: bool,
    pub blocked_by: Option<String>,
}

/// Bounded ring buffer of recent structured changes across the app.
#[derive(Clone, Debug)]
pub struct ChangeLog {
    next_seq: u64,
    cap: usize,
    entries: VecDeque<ChangeRecord>,
}

impl Default for ChangeLog {
    fn default() -> Self {
        Self::with_capacity(24)
    }
}

impl ChangeLog {
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            next_seq: 1,
            cap: cap.max(1),
            entries: VecDeque::with_capacity(cap.max(1)),
        }
    }

    pub fn push_accepted(
        &mut self,
        primitive: impl Into<String>,
        component_id: impl Into<String>,
        summary: impl Into<String>,
        reason: impl Into<String>,
        source: Source,
    ) {
        self.push_inner(
            primitive.into(),
            component_id.into(),
            summary.into(),
            reason.into(),
            source,
            true,
            None,
        );
    }

    pub fn push_blocked(
        &mut self,
        primitive: impl Into<String>,
        component_id: impl Into<String>,
        summary: impl Into<String>,
        reason: impl Into<String>,
        source: Source,
        by: impl Into<String>,
    ) {
        self.push_inner(
            primitive.into(),
            component_id.into(),
            summary.into(),
            reason.into(),
            source,
            false,
            Some(by.into()),
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn push_inner(
        &mut self,
        primitive: String,
        component_id: String,
        summary: String,
        reason: String,
        source: Source,
        accepted: bool,
        blocked_by: Option<String>,
    ) {
        let seq = self.next_seq;
        self.next_seq += 1;
        if self.entries.len() >= self.cap {
            self.entries.pop_back();
        }
        self.entries.push_front(ChangeRecord {
            seq,
            primitive,
            component_id,
            summary,
            reason,
            source,
            accepted,
            blocked_by,
        });
    }

    pub fn entries(&self) -> impl Iterator<Item = &ChangeRecord> {
        self.entries.iter()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn latest(&self) -> Option<&ChangeRecord> {
        self.entries.front()
    }
}
