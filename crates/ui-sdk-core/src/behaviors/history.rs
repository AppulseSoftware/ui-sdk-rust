//! `History` + `StageChanges` behaviors:
//! - Source-scoped Undo/Redo (`undo_last`, `undo_by_source(Source::Agent)`)
//! - Staged agent proposals (`StagedProposal`) so an agent can preview multi-step edits live on
//!   screen and let the human click **Accept** or **Revert**.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::change::Source;

/// One reversible step captured in history or inside a staged agent proposal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub component_id: String,
    pub label: String,
    pub before: Value,
    pub after: Value,
    pub source: Source,
    pub reason: String,
}

/// Source-scoped undo/redo stack.
#[derive(Clone, Debug, Default)]
pub struct UndoStack<S> {
    past: Vec<(Source, String, S)>,
    future: Vec<(Source, String, S)>,
    cap: usize,
}

impl<S: Clone> UndoStack<S> {
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            past: Vec::new(),
            future: Vec::new(),
            cap: cap.max(1),
        }
    }

    pub fn record(&mut self, source: Source, label: impl Into<String>, snapshot_before: S) {
        if self.past.len() >= self.cap {
            self.past.remove(0);
        }
        self.past.push((source, label.into(), snapshot_before));
        self.future.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_undo_source(&self, source: Source) -> bool {
        self.past.iter().any(|(s, _, _)| *s == source)
    }

    pub fn undo(&mut self, current: S) -> Option<(Source, String, S)> {
        let (src, label, prev) = self.past.pop()?;
        self.future.push((src, label.clone(), current));
        Some((src, label, prev))
    }

    pub fn undo_by_source(&mut self, source: Source, current: S) -> Option<(String, S)> {
        let idx = self.past.iter().rposition(|(s, _, _)| *s == source)?;
        let (src, label, prev) = self.past.remove(idx);
        self.future.push((src, label.clone(), current));
        Some((label, prev))
    }

    pub fn redo(&mut self, current: S) -> Option<(Source, String, S)> {
        let (src, label, next) = self.future.pop()?;
        self.past.push((src, label.clone(), current));
        Some((src, label, next))
    }

    pub fn len(&self) -> usize {
        self.past.len()
    }

    pub fn is_empty(&self) -> bool {
        self.past.is_empty()
    }
}

/// A live staged proposal previewed on the real UI before human confirmation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StagedProposal<S> {
    pub title: String,
    pub baseline: S,
    pub diffs: Vec<HistoryEntry>,
}

impl<S> StagedProposal<S> {
    pub fn new(title: impl Into<String>, baseline: S, diffs: Vec<HistoryEntry>) -> Self {
        Self {
            title: title.into(),
            baseline,
            diffs,
        }
    }
}
