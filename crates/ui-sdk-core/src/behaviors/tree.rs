//! `TreeCollection` + `tree_checked_states` behaviors: hierarchical flattening into visible rows,
//! expand/collapse navigation, and cascading tri-state checkboxes (`Unchecked`, `Checked`, `Mixed`).

use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckState {
    Unchecked,
    Checked,
    Mixed,
}

#[derive(Clone, Debug)]
pub struct TreeNode {
    pub id: String,
    pub label: String,
    pub detail: String,
    pub children: Vec<TreeNode>,
}

impl TreeNode {
    pub fn leaf(id: impl Into<String>, label: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            detail: detail.into(),
            children: Vec::new(),
        }
    }

    pub fn branch(
        id: impl Into<String>,
        label: impl Into<String>,
        detail: impl Into<String>,
        children: Vec<TreeNode>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            detail: detail.into(),
            children,
        }
    }

    pub fn is_branch(&self) -> bool {
        !self.children.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VisibleTreeRow<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub detail: &'a str,
    pub parent_id: Option<&'a str>,
    pub depth: usize,
    pub is_branch: bool,
    pub expanded: bool,
    pub check: CheckState,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeCollectionState {
    pub expanded: BTreeSet<String>,
    /// Leaf IDs that are checked (branch states are derived automatically as Checked/Mixed/Unchecked).
    pub checked_leaves: BTreeSet<String>,
    pub selected: Option<String>,
}

impl TreeCollectionState {
    pub fn expand(&mut self, id: impl Into<String>) {
        self.expanded.insert(id.into());
    }

    pub fn collapse(&mut self, id: &str) {
        self.expanded.remove(id);
    }

    pub fn toggle_expand(&mut self, id: &str) -> bool {
        if self.expanded.contains(id) {
            self.expanded.remove(id);
            false
        } else {
            self.expanded.insert(id.to_owned());
            true
        }
    }
}

fn collect_leaf_ids<'a>(node: &'a TreeNode, out: &mut Vec<&'a str>) {
    if node.children.is_empty() {
        out.push(&node.id);
    } else {
        for c in &node.children {
            collect_leaf_ids(c, out);
        }
    }
}

/// Derive a node's tri-state check status from `checked_leaves`.
pub fn node_check_state(node: &TreeNode, checked_leaves: &BTreeSet<String>) -> CheckState {
    if node.children.is_empty() {
        return if checked_leaves.contains(&node.id) {
            CheckState::Checked
        } else {
            CheckState::Unchecked
        };
    }
    let mut leaves = Vec::new();
    collect_leaf_ids(node, &mut leaves);
    let count = leaves.iter().filter(|id| checked_leaves.contains(**id)).count();
    if count == 0 {
        CheckState::Unchecked
    } else if count == leaves.len() {
        CheckState::Checked
    } else {
        CheckState::Mixed
    }
}

fn find_node<'a>(nodes: &'a [TreeNode], id: &str) -> Option<&'a TreeNode> {
    for n in nodes {
        if n.id == id {
            return Some(n);
        }
        if let Some(found) = find_node(&n.children, id) {
            return Some(found);
        }
    }
    None
}

/// Toggle a leaf or an entire branch (cascading down to all descendant leaves).
pub fn toggle_tree_checked(nodes: &[TreeNode], state: &mut TreeCollectionState, id: &str) -> Option<CheckState> {
    let node = find_node(nodes, id)?;
    let current = node_check_state(node, &state.checked_leaves);
    let check_all = current != CheckState::Checked;
    let mut leaves = Vec::new();
    collect_leaf_ids(node, &mut leaves);
    for leaf in leaves {
        if check_all {
            state.checked_leaves.insert(leaf.to_owned());
        } else {
            state.checked_leaves.remove(leaf);
        }
    }
    Some(if check_all {
        CheckState::Checked
    } else {
        CheckState::Unchecked
    })
}

/// Flatten open branches into visible rows with depth, parent, and tri-state check status.
pub fn visible_tree_rows<'a>(
    nodes: &'a [TreeNode],
    state: &TreeCollectionState,
) -> Vec<VisibleTreeRow<'a>> {
    fn walk<'a>(
        nodes: &'a [TreeNode],
        parent: Option<&'a str>,
        depth: usize,
        state: &TreeCollectionState,
        out: &mut Vec<VisibleTreeRow<'a>>,
    ) {
        for n in nodes {
            let is_branch = n.is_branch();
            let expanded = is_branch && state.expanded.contains(&n.id);
            let check = node_check_state(n, &state.checked_leaves);
            out.push(VisibleTreeRow {
                id: &n.id,
                label: &n.label,
                detail: &n.detail,
                parent_id: parent,
                depth,
                is_branch,
                expanded,
                check,
            });
            if expanded {
                walk(&n.children, Some(&n.id), depth + 1, state, out);
            }
        }
    }

    let mut rows = Vec::new();
    walk(nodes, None, 0, state, &mut rows);
    rows
}
