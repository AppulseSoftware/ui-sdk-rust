//! `InlineEdit` behavior: click/Enter to edit in place, Enter/blur to commit, Escape to cancel.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InlineEditPhase {
    Viewing,
    Editing { draft: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineEditState {
    pub value: String,
    pub phase: InlineEditPhase,
}

impl InlineEditState {
    pub fn new(initial: impl Into<String>) -> Self {
        Self {
            value: initial.into(),
            phase: InlineEditPhase::Viewing,
        }
    }

    pub fn is_editing(&self) -> bool {
        matches!(self.phase, InlineEditPhase::Editing { .. })
    }

    pub fn draft(&self) -> &str {
        match &self.phase {
            InlineEditPhase::Viewing => &self.value,
            InlineEditPhase::Editing { draft } => draft,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InlineEditOutcome {
    Started,
    Updated(String),
    Committed { previous: String, value: String },
    Cancelled,
    Ignored,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct InlineEdit {
    pub allow_empty: bool,
}

impl InlineEdit {
    pub fn start(&self, state: &mut InlineEditState) -> InlineEditOutcome {
        if state.is_editing() {
            return InlineEditOutcome::Ignored;
        }
        state.phase = InlineEditPhase::Editing {
            draft: state.value.clone(),
        };
        InlineEditOutcome::Started
    }

    pub fn set_draft(&self, state: &mut InlineEditState, draft: impl Into<String>) -> InlineEditOutcome {
        let draft = draft.into();
        state.phase = InlineEditPhase::Editing {
            draft: draft.clone(),
        };
        InlineEditOutcome::Updated(draft)
    }

    pub fn commit(&self, state: &mut InlineEditState) -> InlineEditOutcome {
        let InlineEditPhase::Editing { draft } = &state.phase else {
            return InlineEditOutcome::Ignored;
        };
        let trimmed = draft.trim().to_owned();
        if trimmed.is_empty() && !self.allow_empty {
            state.phase = InlineEditPhase::Viewing;
            return InlineEditOutcome::Cancelled;
        }
        let previous = std::mem::replace(&mut state.value, trimmed.clone());
        state.phase = InlineEditPhase::Viewing;
        if previous == trimmed {
            InlineEditOutcome::Ignored
        } else {
            InlineEditOutcome::Committed {
                previous,
                value: trimmed,
            }
        }
    }

    pub fn cancel(&self, state: &mut InlineEditState) -> InlineEditOutcome {
        if !state.is_editing() {
            return InlineEditOutcome::Ignored;
        }
        state.phase = InlineEditPhase::Viewing;
        InlineEditOutcome::Cancelled
    }
}
