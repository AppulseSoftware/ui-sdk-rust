//! Composable UI behaviors — framework-free building blocks that combine into custom primitives.

pub mod focus_recovery;
pub mod history;
pub mod inline_edit;
pub mod popup;
pub mod roving;
pub mod scrub;
pub mod selection;
pub mod shortcuts;
pub mod tree;
pub mod typeahead;

pub use focus_recovery::{recover_focus, recover_focus_effect};
pub use history::{HistoryEntry, StagedProposal, UndoStack};
pub use inline_edit::{InlineEdit, InlineEditOutcome, InlineEditPhase, InlineEditState};
pub use popup::{DismissReason, Popup, PopupPreset, PopupState};
pub use roving::{RovingAxis, RovingFocus, RovingItem, RovingOutcome, RovingState};
pub use scrub::{Scrub, ScrubOutcome, ScrubState};
pub use selection::{Selection, SelectionMode, SelectionState};
pub use shortcuts::{Shortcut, ShortcutRegistry};
pub use tree::{
    CheckState, TreeCollectionState, TreeNode, VisibleTreeRow, node_check_state,
    toggle_tree_checked, visible_tree_rows,
};
pub use typeahead::{Typeahead, TypeaheadState, fuzzy_score, match_ranges, match_segments};
