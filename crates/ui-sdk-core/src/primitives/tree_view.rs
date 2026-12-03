//! `TreeView` primitive: composes `TreeCollection` + `tree_checked_states` + `RovingFocus`.
//!
//! Supports Up/Down/Home/End navigation, Right to expand (or step into first child), Left to
//! collapse (or jump to parent), Space to toggle cascading tri-state checkboxes, and Agent actions.

use serde_json::Value;

use crate::agent::{AgentAction, AgentError, AgentItem, AgentSchema};
use crate::behaviors::{
    CheckState, RovingFocus, RovingItem, RovingOutcome, RovingState, TreeCollectionState, TreeNode,
    VisibleTreeRow, toggle_tree_checked, visible_tree_rows,
};
use crate::change::{Change, ChangeOutcome, ChangePolicy, Source};
use crate::effect::{Effects, UiEffect};
use crate::input::{Key, KeyEvent};
use crate::slot::{FocusMode, Slot, SlotSpec};
use crate::{Primitive, StepOutput};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeViewState {
    pub tree: TreeCollectionState,
    pub roving: RovingState,
}

impl TreeViewState {
    pub fn new(
        expanded: impl IntoIterator<Item = &'static str>,
        checked_leaves: impl IntoIterator<Item = &'static str>,
    ) -> Self {
        let mut tree = TreeCollectionState::default();
        for id in expanded {
            tree.expand(id);
        }
        for id in checked_leaves {
            tree.checked_leaves.insert(id.to_owned());
        }
        Self {
            tree,
            roving: RovingState::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TreeReason {
    ExpandToggle,
    CheckToggle,
    KeyboardNav,
    Agent,
}

impl std::fmt::Display for TreeReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::ExpandToggle => "expand-toggle",
            Self::CheckToggle => "check-toggle",
            Self::KeyboardNav => "keyboard-nav",
            Self::Agent => "agent",
        })
    }
}

#[derive(Clone, Debug)]
pub enum TreeAction {
    ToggleExpand(String),
    ToggleCheck(String),
    FocusRow(String),
    KeyDown(KeyEvent),
}

#[derive(Clone, Copy, Debug)]
pub struct TreeOptions<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub nodes: &'a [TreeNode],
    pub policy: ChangePolicy,
}

pub struct TreeRowSlot<'a> {
    pub row: VisibleTreeRow<'a>,
    pub focused: bool,
    pub item_slot: SlotSpec<TreeAction>,
    pub check_slot: SlotSpec<TreeAction>,
    pub toggle_slot: Option<SlotSpec<TreeAction>>,
}

pub struct TreeSlots<'a> {
    pub tree: SlotSpec<TreeAction>,
    pub rows: Vec<TreeRowSlot<'a>>,
    pub checked_count: usize,
}

pub struct TreeView;

const TREE_KEYS: &[Key] = &[
    Key::Up,
    Key::Down,
    Key::Left,
    Key::Right,
    Key::Home,
    Key::End,
    Key::Space,
    Key::Enter,
];

impl Primitive for TreeView {
    const NAME: &'static str = "tree-view";

    type State = TreeViewState;
    type Options<'a> = TreeOptions<'a>;
    type Action = TreeAction;
    type Value = String;
    type Reason = TreeReason;
    type Slots<'a> = TreeSlots<'a>;

    fn step(
        state: &mut Self::State,
        opts: &Self::Options<'_>,
        action: Self::Action,
        source: Source,
    ) -> StepOutput<Self::Value, Self::Reason> {
        let rows = visible_tree_rows(opts.nodes, &state.tree);
        let roving_items: Vec<RovingItem<'_>> =
            rows.iter().map(|r| RovingItem::enabled(r.id)).collect();
        let roving = RovingFocus::vertical().wrap(false);

        match action {
            TreeAction::FocusRow(id) => {
                state.roving.set_active(id.clone());
                state.tree.selected = Some(id);
                StepOutput::effects_only(Effects::none())
            }
            TreeAction::ToggleExpand(id) => {
                let expanded = state.tree.toggle_expand(&id);
                state.roving.set_active(id.clone());
                let prev = if expanded { "collapsed" } else { "expanded" };
                let next = if expanded { "expanded" } else { "collapsed" };
                StepOutput {
                    effects: Effects::one(UiEffect::AnnouncePolite(format!("{id} {next}"))),
                    change: ChangeOutcome::Accepted(Change::new(
                        format!("{id}:{prev}"),
                        format!("{id}:{next}"),
                        if source == Source::Agent {
                            TreeReason::Agent
                        } else {
                            TreeReason::ExpandToggle
                        },
                        source,
                    )),
                    consumed: true,
                }
            }
            TreeAction::ToggleCheck(id) => {
                let before_count = state.tree.checked_leaves.len();
                let candidate = Change::new(
                    format!("{before_count} checked"),
                    format!("toggle:{id}"),
                    if source == Source::Agent {
                        TreeReason::Agent
                    } else {
                        TreeReason::CheckToggle
                    },
                    source,
                );
                if let Err(by) = opts.policy.check(source) {
                    return StepOutput {
                        effects: Effects::one(UiEffect::AnnounceAssertive(format!(
                            "Tree check blocked: {by}"
                        ))),
                        change: ChangeOutcome::Blocked {
                            change: candidate,
                            by,
                        },
                        consumed: true,
                    };
                }
                let Some(next_state) = toggle_tree_checked(opts.nodes, &mut state.tree, &id) else {
                    return StepOutput::ignored();
                };
                state.roving.set_active(id.clone());
                let after_count = state.tree.checked_leaves.len();
                let label = match next_state {
                    CheckState::Checked => "checked",
                    CheckState::Unchecked => "unchecked",
                    CheckState::Mixed => "mixed",
                };
                StepOutput {
                    effects: Effects::one(UiEffect::AnnouncePolite(format!(
                        "{id} {label} ({after_count} services active)"
                    ))),
                    change: ChangeOutcome::Accepted(Change::new(
                        format!("{before_count} active"),
                        format!("{after_count} active"),
                        if source == Source::Agent {
                            TreeReason::Agent
                        } else {
                            TreeReason::CheckToggle
                        },
                        source,
                    )),
                    consumed: true,
                }
            }
            TreeAction::KeyDown(ev) => {
                roving.sync_active(&mut state.roving, state.tree.selected.as_deref(), &roving_items);
                let active_id = state.roving.active.clone();

                match ev.key {
                    Key::Right => {
                        if let Some(id) = active_id
                            && let Some(idx) = rows.iter().position(|r| r.id == id)
                        {
                            let r = &rows[idx];
                            if r.is_branch && !r.expanded {
                                return Self::step(
                                    state,
                                    opts,
                                    TreeAction::ToggleExpand(id),
                                    Source::Keyboard,
                                );
                            } else if r.is_branch && r.expanded && idx + 1 < rows.len() {
                                let child = rows[idx + 1].id.to_owned();
                                state.roving.set_active(child.clone());
                                return StepOutput::effects_only(Effects::one(UiEffect::Focus {
                                    key: format!("{}/row/{child}", opts.id),
                                    ring: true,
                                }));
                            }
                        }
                        StepOutput::ignored()
                    }
                    Key::Left => {
                        if let Some(id) = active_id
                            && let Some(r) = rows.iter().find(|r| r.id == id)
                        {
                            if r.is_branch && r.expanded {
                                return Self::step(
                                    state,
                                    opts,
                                    TreeAction::ToggleExpand(id),
                                    Source::Keyboard,
                                );
                            } else if let Some(parent) = r.parent_id {
                                let parent = parent.to_owned();
                                state.roving.set_active(parent.clone());
                                return StepOutput::effects_only(Effects::one(UiEffect::Focus {
                                    key: format!("{}/row/{parent}", opts.id),
                                    ring: true,
                                }));
                            }
                        }
                        StepOutput::ignored()
                    }
                    Key::Space => {
                        if let Some(id) = active_id {
                            Self::step(state, opts, TreeAction::ToggleCheck(id), Source::Keyboard)
                        } else {
                            StepOutput::ignored()
                        }
                    }
                    _ => match roving.handle_key(&mut state.roving, &ev, &roving_items) {
                        RovingOutcome::Moved(next) => {
                            state.tree.selected = Some(next.clone());
                            StepOutput::effects_only(Effects::one(UiEffect::Focus {
                                key: format!("{}/row/{next}", opts.id),
                                ring: true,
                            }))
                        }
                        RovingOutcome::Activate(id) => {
                            Self::step(state, opts, TreeAction::ToggleCheck(id), Source::Keyboard)
                        }
                        RovingOutcome::Ignored => StepOutput::ignored(),
                    },
                }
            }
        }
    }

    fn slots<'a>(state: &'a Self::State, opts: &Self::Options<'a>) -> Self::Slots<'a> {
        let visible = visible_tree_rows(opts.nodes, &state.tree);
        let roving_items: Vec<RovingItem<'_>> =
            visible.iter().map(|r| RovingItem::enabled(r.id)).collect();

        let tree = Slot::tree(format!("{}/tree", opts.id))
            .label(opts.label)
            .multiselectable(true)
            .keys(TREE_KEYS)
            .on_key(|ev| Some(TreeAction::KeyDown(ev.clone())))
            .build();

        let rows = visible
            .into_iter()
            .map(|r| {
                let focused = state.roving.is_active(r.id);
                let tab_stop = state
                    .roving
                    .is_tab_stop(r.id, state.tree.selected.as_deref(), &roving_items);
                let mut builder = Slot::treeitem(format!("{}/row/{}", opts.id, r.id))
                    .label(r.label)
                    .level((r.depth + 1) as u32)
                    .check_state(r.check)
                    .focus(FocusMode::Roving { tab_stop })
                    .selected(r.check == CheckState::Checked)
                    .press(TreeAction::ToggleCheck(r.id.to_owned()));
                if r.is_branch {
                    builder = builder.expanded(r.expanded);
                }

                let check_slot = Slot::checkbox(format!("{}/check/{}", opts.id, r.id))
                    .label(format!("Include {}", r.label))
                    .check_state(r.check)
                    .press(TreeAction::ToggleCheck(r.id.to_owned()))
                    .build();

                let toggle_slot = r.is_branch.then(|| {
                    Slot::button(format!("{}/toggle/{}", opts.id, r.id))
                        .label(format!("Toggle {}", r.label))
                        .expanded(r.expanded)
                        .press(TreeAction::ToggleExpand(r.id.to_owned()))
                        .build()
                });

                TreeRowSlot {
                    row: r,
                    focused,
                    item_slot: builder.build(),
                    check_slot,
                    toggle_slot,
                }
            })
            .collect();

        TreeSlots {
            tree,
            rows,
            checked_count: state.tree.checked_leaves.len(),
        }
    }

    fn agent_schema(state: &Self::State, opts: &Self::Options<'_>) -> AgentSchema {
        let mut items = Vec::new();
        fn collect(nodes: &[TreeNode], out: &mut Vec<AgentItem>) {
            for n in nodes {
                out.push(AgentItem {
                    value: n.id.clone(),
                    label: n.label.clone(),
                    disabled: false,
                });
                collect(&n.children, out);
            }
        }
        collect(opts.nodes, &mut items);

        let checked: Vec<String> = state.tree.checked_leaves.iter().cloned().collect();
        AgentSchema::new(opts.id, Self::NAME, opts.label)
            .value(checked)
            .closed_items(items)
            .action(AgentAction::new("toggleCheck").arg("nodeId", "string"))
            .action(AgentAction::new("toggleExpand").arg("nodeId", "string"))
    }

    fn agent_invoke(
        id: &str,
        action: &str,
        args: &[Value],
    ) -> Result<Self::Action, AgentError> {
        let node_id = args
            .first()
            .and_then(Value::as_str)
            .ok_or_else(|| AgentError::InvalidArgs {
                component: id.to_owned(),
                action: action.to_owned(),
                message: "expected string arg `nodeId`".into(),
            })?;
        match action {
            "toggleCheck" | "check" => Ok(TreeAction::ToggleCheck(node_id.to_owned())),
            "toggleExpand" | "expand" => Ok(TreeAction::ToggleExpand(node_id.to_owned())),
            _ => Err(AgentError::UnknownAction {
                component: id.to_owned(),
                action: action.to_owned(),
            }),
        }
    }
}
