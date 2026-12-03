//! `ui-sdk-rust` Studio — Native macOS Sequoia showcase built on `anomalyco/rune` + `ui-sdk-mcp`.
//!
//! - 12 composable framework-free behaviors (`ui-sdk-core`)
//! - 8 compile-time WAI-ARIA typestate primitives (`ui-sdk-core` + `ui-sdk-rune`)
//! - Live embedded Streamable HTTP MCP server (`http://127.0.0.1:7744/mcp`) exposing
//!   `snapshot`, `query`, `act` (with `stage: true` preview), `accept_staged`, and `revert_staged`

#![forbid(unsafe_code)]

mod components;
mod palette;

use std::sync::OnceLock;

use rune::{App, AppSpec, Cx, El, LiveRegion, ScrollSpec, Tx, col, el, row, text};
use serde_json::{Value, json};
use ui_sdk_core::agent::{AgentError, AgentSchema, AgentSnapshot};
use ui_sdk_core::behaviors::{
    HistoryEntry, InlineEditState, StagedProposal, TreeNode, UndoStack,
};
use ui_sdk_core::change::{ChangeLog, ChangePolicy, Source};
use ui_sdk_core::primitives::{
    EnvPicker, InlineText, InlineTextOptions, MultiSelectAction, MultiSelectOptions,
    MultiSelectState, PickerItem, PickerOptions, PickerState, RatingOptions, RatingState,
    ScrubSlider, SegmentedTabs, SliderOptions, SliderState, StarRating, SwitchOptions, SwitchState,
    TabActivation, TabItem, TabOptions, TabState, TagMultiSelect, TagOption, ToggleSwitch,
    TreeOptions, TreeView, TreeViewState,
};
use ui_sdk_mcp::{McpConfig, McpTarget, StageResult};
use ui_sdk_rune::agent::{ActStep, AgentBridge, BatchActResult};
use ui_sdk_rune::{OverlayLayer, SdkHost, apply_effects, dispatch_copy, root_with_layer};

use crate::components::{
    mac_button, mac_quiet_button, mac_row, mac_section, render_appearance_segmented,
    render_macos_inline_text, render_macos_popup_picker, render_macos_rating,
    render_macos_region_tokens, render_macos_slider, render_macos_switch, render_macos_tree,
    render_sidebar_nav,
};
use crate::palette::{Palette, font};

const ENVS: &[PickerItem<'static>] = &[
    PickerItem::new("prod", "Production", "us-east-1 · 12 edge PoPs"),
    PickerItem::new("staging", "Staging", "eu-central-1 · pre-release"),
    PickerItem::new("preview", "Preview", "iad1 · PR #418 ephemeral"),
    PickerItem::new("canary", "Canary", "global · 5% progressive ring"),
    PickerItem::new("sandbox", "Sandbox", "local · isolated replay").disabled(true),
];

const WORKSPACE_TABS: &[TabItem<'static>] = &[
    TabItem::new("controls", "Deployment"),
    TabItem::new("tree", "Topology"),
    TabItem::new("mcp", "MCP Bridge"),
    TabItem::new("behaviors", "Behaviors"),
];

const REGIONS: &[TagOption<'static>] = &[
    TagOption::new("iad1", "US East", "iad1"),
    TagOption::new("sfo1", "US West", "sfo1"),
    TagOption::new("fra1", "Frankfurt", "fra1"),
    TagOption::new("sin1", "Singapore", "sin1"),
    TagOption::new("hnd1", "Tokyo", "hnd1"),
    TagOption::new("gru1", "São Paulo", "gru1"),
];

fn service_topology() -> &'static [TreeNode] {
    static NODES: OnceLock<Vec<TreeNode>> = OnceLock::new();
    NODES.get_or_init(|| {
        vec![
            TreeNode::branch(
                "edge",
                "Edge Runtime",
                "3 workers",
                vec![
                    TreeNode::leaf("edge/router", "Geo Router", "p99 4 ms"),
                    TreeNode::leaf("edge/waf", "WAF Shield", "Active"),
                    TreeNode::leaf("edge/cache", "Asset Cache", "98.4% hit"),
                ],
            ),
            TreeNode::branch(
                "core",
                "Core API",
                "2 services",
                vec![
                    TreeNode::leaf("core/auth", "Auth Gateway", "OAuth + MCP"),
                    TreeNode::leaf("core/billing", "Metering Pipeline", "Batched"),
                ],
            ),
            TreeNode::leaf("telemetry", "Realtime Telemetry", "OTLP"),
        ]
    })
}

/// Cloneable snapshot of all domain primitive states for source-scoped Undo & Staged Proposals.
#[derive(Clone, Debug, PartialEq)]
pub struct StudioSnapshot {
    pub env: PickerState,
    pub rollout: SliderState,
    pub response_ms: SliderState,
    pub auto_rollback: SwitchState,
    pub edge_cache: SwitchState,
    pub rating: RatingState,
    pub services: TreeViewState,
    pub regions: MultiSelectState,
    pub release_name: InlineEditState,
}

pub struct StudioState {
    pub dark_mode: SwitchState,
    pub tab: TabState,
    pub env: PickerState,
    pub rollout: SliderState,
    pub response_ms: SliderState,
    pub auto_rollback: SwitchState,
    pub edge_cache: SwitchState,
    pub agent_autonomy: SwitchState,
    pub rating: RatingState,
    pub services: TreeViewState,
    pub regions: MultiSelectState,
    pub release_name: InlineEditState,
    pub undo: UndoStack<StudioSnapshot>,
    pub staged: Option<StagedProposal<StudioSnapshot>>,
    pub log: ChangeLog,
    pub announcement: String,
    pub mcp_endpoint: String,
    pub mcp_online: bool,
    pub mcp_requests: u64,
}

impl Default for StudioState {
    fn default() -> Self {
        let mut log = ChangeLog::with_capacity(16);
        log.push_accepted(
            "env-picker",
            "deploy-env",
            "preview → prod",
            "item-press",
            Source::Pointer,
        );
        log.push_accepted(
            "scrub-slider",
            "canary-rollout",
            "25 → 45",
            "scrub-commit",
            Source::Pointer,
        );
        log.push_accepted(
            "star-rating",
            "release-rating",
            "3 → 4",
            "arrow-nav",
            Source::Keyboard,
        );
        Self {
            dark_mode: SwitchState::new(true),
            tab: TabState::new("controls"),
            env: PickerState::new("prod"),
            rollout: SliderState::new(45.0),
            response_ms: SliderState::new(220.0),
            auto_rollback: SwitchState::new(true),
            edge_cache: SwitchState::new(true),
            agent_autonomy: SwitchState::new(true),
            rating: RatingState::new(4),
            services: TreeViewState::new(
                ["edge", "core"],
                ["edge/router", "edge/cache", "core/auth", "telemetry"],
            ),
            regions: MultiSelectState::with_selected(["iad1", "fra1", "hnd1"]),
            release_name: InlineEditState::new("aurora-v2.4"),
            undo: UndoStack::with_capacity(20),
            staged: None,
            log,
            announcement: String::new(),
            mcp_endpoint: "http://127.0.0.1:7744/mcp".into(),
            mcp_online: false,
            mcp_requests: 0,
        }
    }
}

impl StudioState {
    pub fn policy(&self) -> ChangePolicy {
        if self.agent_autonomy.checked {
            ChangePolicy::allow_all()
        } else {
            ChangePolicy::human_only()
        }
    }

    pub fn capture_snapshot(&self) -> StudioSnapshot {
        StudioSnapshot {
            env: self.env.clone(),
            rollout: self.rollout.clone(),
            response_ms: self.response_ms.clone(),
            auto_rollback: self.auto_rollback,
            edge_cache: self.edge_cache,
            rating: self.rating.clone(),
            services: self.services.clone(),
            regions: self.regions.clone(),
            release_name: self.release_name.clone(),
        }
    }

    pub fn restore_snapshot(&mut self, snap: StudioSnapshot) {
        self.env = snap.env;
        self.rollout = snap.rollout;
        self.response_ms = snap.response_ms;
        self.auto_rollback = snap.auto_rollback;
        self.edge_cache = snap.edge_cache;
        self.rating = snap.rating;
        self.services = snap.services;
        self.regions = snap.regions;
        self.release_name = snap.release_name;
    }

    pub fn stage_proposal(
        &mut self,
        title: impl Into<String>,
        steps: &[ActStep],
        tx: &mut Tx,
    ) -> StageResult {
        let title = title.into();
        let baseline = self
            .staged
            .as_ref()
            .map(|p| p.baseline.clone())
            .unwrap_or_else(|| self.capture_snapshot());

        let bridge = build_agent_bridge();
        let before_snap = bridge.snapshot(self);
        let (res, fx) = bridge.act_batch(self, steps);
        apply_effects(fx, self, tx);

        let mut diffs = Vec::new();
        for step in &res.steps {
            if step.status == "ok" {
                let before_val = before_snap
                    .find(&step.target)
                    .and_then(|c| c.value.clone())
                    .unwrap_or(Value::Null);
                let after_val = step.value.clone().unwrap_or(Value::Null);
                if before_val != after_val {
                    diffs.push(HistoryEntry {
                        component_id: step.target.clone(),
                        label: step.action.clone(),
                        before: before_val,
                        after: after_val,
                        source: Source::Agent,
                        reason: "staged".into(),
                    });
                }
            }
        }

        let staged_ok = !diffs.is_empty();
        if staged_ok {
            self.staged = Some(StagedProposal::new(title.clone(), baseline, diffs));
            self.announcement = format!("Staged proposal \"{title}\"");
        }

        StageResult {
            title,
            steps: res.steps,
            staged: staged_ok,
            snapshot: res.snapshot,
        }
    }

    pub fn accept_staged(&mut self) -> bool {
        let Some(proposal) = self.staged.take() else {
            return false;
        };
        self.undo
            .record(Source::Agent, proposal.title.clone(), proposal.baseline);
        self.log.push_accepted(
            "stage-changes",
            "proposal",
            format!("applied ({} changes)", proposal.diffs.len()),
            "human-accept",
            Source::Pointer,
        );
        self.announcement = format!("Applied \"{}\"", proposal.title);
        true
    }

    pub fn revert_staged_or_last_agent(&mut self) -> bool {
        if let Some(proposal) = self.staged.take() {
            self.restore_snapshot(proposal.baseline);
            self.log.push_accepted(
                "stage-changes",
                "proposal",
                format!("reverted ({} changes)", proposal.diffs.len()),
                "human-revert",
                Source::Pointer,
            );
            self.announcement = format!("Reverted \"{}\"", proposal.title);
            return true;
        }
        let cur = self.capture_snapshot();
        if let Some((label, prev)) = self.undo.undo_by_source(Source::Agent, cur) {
            self.restore_snapshot(prev);
            self.log.push_accepted(
                "history",
                "undo-agent",
                format!("undid {label}"),
                "undo-agent",
                Source::Programmatic,
            );
            self.announcement = format!("Undid {label}");
            return true;
        }
        false
    }
}

impl SdkHost for StudioState {
    fn change_log_mut(&mut self) -> &mut ChangeLog {
        &mut self.log
    }

    fn set_announcement(&mut self, msg: String) {
        self.announcement = msg;
    }
}

impl McpTarget for StudioState {
    fn mcp_snapshot(&self) -> AgentSnapshot {
        build_agent_bridge().snapshot(self)
    }

    fn mcp_query(&self, ref_or_label: &str) -> Result<AgentSchema, AgentError> {
        build_agent_bridge().query(self, ref_or_label)
    }

    fn mcp_act(&mut self, steps: &[ActStep], tx: &mut Tx) -> BatchActResult {
        let before = self.capture_snapshot();
        let bridge = build_agent_bridge();
        let (res, fx) = bridge.act_batch(self, steps);
        apply_effects(fx, self, tx);
        if res.steps.iter().any(|s| s.status == "ok") {
            self.undo
                .record(Source::Agent, format!("MCP ({} steps)", steps.len()), before);
        }
        res
    }

    fn mcp_stage(&mut self, title: String, steps: &[ActStep], tx: &mut Tx) -> StageResult {
        self.stage_proposal(title, steps, tx)
    }

    fn mcp_accept_staged(&mut self, _tx: &mut Tx) -> Value {
        let ok = self.accept_staged();
        json!({ "accepted": ok, "snapshot": self.mcp_snapshot() })
    }

    fn mcp_revert_staged(&mut self, _tx: &mut Tx) -> Value {
        let ok = self.revert_staged_or_last_agent();
        json!({ "reverted": ok, "snapshot": self.mcp_snapshot() })
    }

    fn mcp_note_request(&mut self, _method: &str) {
        self.mcp_requests += 1;
    }
}

// ─── Option Builders ───────────────────────────────────────────────────────────

fn env_opts(s: &StudioState) -> PickerOptions<'static> {
    PickerOptions {
        id: "deploy-env",
        label: "Target Environment",
        items: ENVS,
        policy: s.policy(),
    }
}

fn tab_opts(_s: &StudioState) -> TabOptions<'static> {
    TabOptions {
        id: "workspace-tabs",
        label: "Sidebar",
        items: WORKSPACE_TABS,
        activation: TabActivation::Automatic,
        policy: ChangePolicy::allow_all(),
    }
}

fn rollout_opts(s: &StudioState) -> SliderOptions<'static> {
    SliderOptions {
        id: "canary-rollout",
        label: "Canary Rollout",
        unit: "%",
        min: 0.0,
        max: 100.0,
        step: 5.0,
        policy: s.policy(),
    }
}

fn response_opts(s: &StudioState) -> SliderOptions<'static> {
    SliderOptions {
        id: "spring-response",
        label: "Spring Response",
        unit: "ms",
        min: 100.0,
        max: 500.0,
        step: 20.0,
        policy: s.policy(),
    }
}

fn rollback_opts(s: &StudioState) -> SwitchOptions<'static> {
    SwitchOptions {
        id: "auto-rollback",
        label: "Auto-rollback",
        description: Some("Revert if p99 error rate exceeds 0.5%"),
        disabled: false,
        policy: s.policy(),
    }
}

fn edge_opts(s: &StudioState) -> SwitchOptions<'static> {
    SwitchOptions {
        id: "edge-cache",
        label: "Edge cache warming",
        description: Some("Pre-hydrate assets across active regions"),
        disabled: false,
        policy: s.policy(),
    }
}

fn autonomy_opts(_s: &StudioState) -> SwitchOptions<'static> {
    SwitchOptions {
        id: "agent-autonomy",
        label: "Allow agent actions",
        description: Some("Permit MCP and Source::Agent mutations"),
        disabled: false,
        policy: ChangePolicy::human_only(),
    }
}

fn dark_opts(_s: &StudioState) -> SwitchOptions<'static> {
    SwitchOptions {
        id: "theme-dark",
        label: "Appearance",
        description: None,
        disabled: false,
        policy: ChangePolicy::allow_all(),
    }
}

fn rating_opts(s: &StudioState) -> RatingOptions<'static> {
    RatingOptions {
        id: "release-rating",
        label: "Release Confidence",
        policy: s.policy(),
    }
}

fn tree_opts(s: &StudioState) -> TreeOptions<'static> {
    TreeOptions {
        id: "service-tree",
        label: "Service Topology",
        nodes: service_topology(),
        policy: s.policy(),
    }
}

fn region_opts(s: &StudioState) -> MultiSelectOptions<'static> {
    MultiSelectOptions {
        id: "edge-regions",
        label: "Edge Regions",
        items: REGIONS,
        policy: s.policy(),
    }
}

fn release_opts(s: &StudioState) -> InlineTextOptions<'static> {
    InlineTextOptions {
        id: "release-name",
        label: "Release Codename",
        policy: s.policy(),
    }
}

pub fn build_agent_bridge() -> AgentBridge<StudioState> {
    let mut bridge = AgentBridge::new();
    bridge.register::<EnvPicker>("deploy-env", |s| &s.env, |s| &mut s.env, env_opts);
    bridge.register::<ScrubSlider>(
        "canary-rollout",
        |s| &s.rollout,
        |s| &mut s.rollout,
        rollout_opts,
    );
    bridge.register::<ScrubSlider>(
        "spring-response",
        |s| &s.response_ms,
        |s| &mut s.response_ms,
        response_opts,
    );
    bridge.register::<StarRating>(
        "release-rating",
        |s| &s.rating,
        |s| &mut s.rating,
        rating_opts,
    );
    bridge.register::<ToggleSwitch>(
        "auto-rollback",
        |s| &s.auto_rollback,
        |s| &mut s.auto_rollback,
        rollback_opts,
    );
    bridge.register::<ToggleSwitch>(
        "edge-cache",
        |s| &s.edge_cache,
        |s| &mut s.edge_cache,
        edge_opts,
    );
    bridge.register::<TreeView>(
        "service-tree",
        |s| &s.services,
        |s| &mut s.services,
        tree_opts,
    );
    bridge.register::<TagMultiSelect>(
        "edge-regions",
        |s| &s.regions,
        |s| &mut s.regions,
        region_opts,
    );
    bridge.register::<InlineText>(
        "release-name",
        |s| &s.release_name,
        |s| &mut s.release_name,
        release_opts,
    );
    bridge.register::<SegmentedTabs>("workspace-tabs", |s| &s.tab, |s| &mut s.tab, tab_opts);
    bridge
}

// ─── Native macOS Sidebar & Detail Panes ───────────────────────────────────────

fn sidebar(s: &StudioState, p: Palette, top_inset: f32) -> El {
    let tab_dispatch = dispatch_copy::<StudioState, SegmentedTabs>(
        "workspace-tabs",
        |s| &mut s.tab,
        tab_opts,
    );
    let dark_dispatch =
        dispatch_copy::<StudioState, ToggleSwitch>("theme-dark", |s| &mut s.dark_mode, dark_opts);

    let mcp_status = row()
        .center_y()
        .gap(6.0)
        .child(
            el().size(6.5, 6.5)
                .radius(3.25)
                .fill(if s.mcp_online { p.green } else { p.text_tertiary }),
        )
        .child(
            text(if s.mcp_requests > 0 {
                format!("MCP · {} requests", s.mcp_requests)
            } else if s.mcp_online {
                "MCP · 127.0.0.1:7744".into()
            } else {
                "MCP · :7744".into()
            })
            .font(font::CAPTION)
            .color(p.text_secondary),
        );

    col()
        .key("sidebar")
        .w(214.0)
        .h_full()
        .fill(p.sidebar_bg)
        .child(
            // Draggable macOS traffic-light clearance band
            el().key("sidebar-drag")
                .w_full()
                .h(top_inset.max(44.0))
                .window_drag(),
        )
        .child(
            col()
                .w_full()
                .grow(1.0)
                .px(10.0)
                .gap(6.0)
                .child(
                    text("Studio")
                        .font(font::SIDEBAR_GROUP)
                        .color(p.text_tertiary)
                        .pl(10.0),
                )
                .child(render_sidebar_nav(p, &s.tab, &tab_opts(s), &tab_dispatch)),
        )
        .child(el().w_full().h(1.0).fill(p.separator).a11y_hidden())
        .child(
            col()
                .w_full()
                .px(14.0)
                .py(12.0)
                .gap(10.0)
                .child(mcp_status)
                .child(render_appearance_segmented(
                    p,
                    s.dark_mode.checked,
                    &dark_dispatch,
                )),
        )
}

fn toolbar(s: &StudioState, p: Palette) -> El {
    let title = match s.tab.value.as_str() {
        "tree" => "Topology",
        "mcp" => "MCP Bridge",
        "behaviors" => "Behaviors",
        _ => "Deployment",
    };

    let mut actions = row().center_y().gap(8.0);
    if s.undo.can_undo_source(Source::Agent) || s.staged.is_some() {
        actions = actions.child(mac_button(
            p,
            "toolbar-undo",
            "Undo Agent",
            false,
            |s: &mut StudioState, _| {
                s.revert_staged_or_last_agent();
            },
        ));
    }
    actions = actions.child(mac_button(
        p,
        "toolbar-stage",
        "Preview Proposal",
        false,
        |s: &mut StudioState, tx| {
            let steps = vec![
                ActStep {
                    target: "Target Environment".into(),
                    action: "select".into(),
                    args: vec![json!("staging")],
                },
                ActStep {
                    target: "Canary Rollout".into(),
                    action: "setValue".into(),
                    args: vec![json!(75)],
                },
                ActStep {
                    target: "Release Confidence".into(),
                    action: "rate".into(),
                    args: vec![json!(5)],
                },
            ];
            s.stage_proposal("Staging 75% Rollout", &steps, tx);
        },
    ));

    row()
        .key("toolbar")
        .w_full()
        .h(52.0)
        .px(26.0)
        .center_y()
        .justify_between()
        .window_drag()
        .child(text(title).font(font::WINDOW_TITLE).color(p.text))
        .child(actions)
}

fn staged_confirmation_bar(s: &StudioState, p: Palette) -> Option<El> {
    let proposal = s.staged.as_ref()?;
    let fmt_val = |v: &Value| -> String {
        match v {
            Value::String(s) => s.clone(),
            Value::Number(n) => n
                .as_f64()
                .map(|f| if (f.fract()).abs() < 1e-6 { format!("{f:.0}") } else { format!("{f}") })
                .unwrap_or_else(|| n.to_string()),
            other => other.to_string(),
        }
    };
    let summary = proposal
        .diffs
        .iter()
        .take(3)
        .map(|d| {
            let short = d.component_id.split_whitespace().last().unwrap_or(&d.component_id);
            format!("{short} → {}", fmt_val(&d.after))
        })
        .collect::<Vec<_>>()
        .join("  ·  ");

    Some(
        row()
            .key("staged-banner")
            .w_full()
            .px(14.0)
            .py(10.0)
            .center_y()
            .justify_between()
            .gap(12.0)
            .radius(10.0)
            .fill(p.card)
            .border(1.0, p.accent.alpha(0.45))
            .shadow(1.0, 6.0, p.shadow_md)
            .child(
                col()
                    .gap(2.0)
                    .child(
                        text(format!("Proposed: {}", proposal.title))
                            .font(font::SECTION)
                            .color(p.text),
                    )
                    .child(
                        text(summary)
                            .font(font::ROW_SUBTITLE)
                            .color(p.text_secondary),
                    ),
            )
            .child(
                row()
                    .center_y()
                    .gap(8.0)
                    .child(mac_button(
                        p,
                        "staged-revert",
                        "Revert",
                        false,
                        |s: &mut StudioState, _| {
                            s.revert_staged_or_last_agent();
                        },
                    ))
                    .child(mac_button(
                        p,
                        "staged-accept",
                        "Apply",
                        true,
                        |s: &mut StudioState, _| {
                            s.accept_staged();
                        },
                    )),
            ),
    )
}

fn deployment_pane(s: &StudioState, p: Palette, layer: &mut OverlayLayer) -> El {
    let env_dispatch =
        dispatch_copy::<StudioState, EnvPicker>("deploy-env", |s| &mut s.env, env_opts);
    let rollout_dispatch = dispatch_copy::<StudioState, ScrubSlider>(
        "canary-rollout",
        |s| &mut s.rollout,
        rollout_opts,
    );
    let response_dispatch = dispatch_copy::<StudioState, ScrubSlider>(
        "spring-response",
        |s| &mut s.response_ms,
        response_opts,
    );
    let rollback_dispatch = dispatch_copy::<StudioState, ToggleSwitch>(
        "auto-rollback",
        |s| &mut s.auto_rollback,
        rollback_opts,
    );
    let edge_dispatch = dispatch_copy::<StudioState, ToggleSwitch>(
        "edge-cache",
        |s| &mut s.edge_cache,
        edge_opts,
    );
    let autonomy_dispatch = dispatch_copy::<StudioState, ToggleSwitch>(
        "agent-autonomy",
        |s| &mut s.agent_autonomy,
        autonomy_opts,
    );
    let rating_dispatch = dispatch_copy::<StudioState, StarRating>(
        "release-rating",
        |s| &mut s.rating,
        rating_opts,
    );

    let env_detail = ENVS
        .iter()
        .find(|i| i.key == s.env.value)
        .map(|i| i.detail)
        .unwrap_or("");

    let target_section = mac_section(
        p,
        "sec-target",
        "Target",
        None,
        [
            mac_row(
                p,
                "row-env",
                "Environment",
                None,
                render_macos_popup_picker(p, &s.env, &env_opts(s), &env_dispatch, layer),
            ),
            mac_row(
                p,
                "row-region",
                "Cluster",
                None,
                text(env_detail)
                    .font(font::ROW_SUBTITLE)
                    .color(p.text_secondary),
            ),
        ],
    );

    let rollout_section = mac_section(
        p,
        "sec-rollout",
        "Progressive Rollout",
        None,
        [
            mac_row(
                p,
                "row-canary",
                "Canary traffic",
                Some("Hold Shift for fine stepping; press Esc mid-drag to cancel"),
                render_macos_slider(p, &s.rollout, &rollout_opts(s), &rollout_dispatch),
            ),
            mac_row(
                p,
                "row-response",
                "Spring response",
                None,
                render_macos_slider(p, &s.response_ms, &response_opts(s), &response_dispatch),
            ),
        ],
    );

    let safety_section = mac_section(
        p,
        "sec-safety",
        "Safety & Confidence",
        None,
        [
            mac_row(
                p,
                "row-rollback",
                "Auto-rollback",
                Some("Revert automatically if p99 error rate exceeds 0.5%"),
                render_macos_switch(p, &s.auto_rollback, &rollback_opts(s), &rollback_dispatch),
            ),
            mac_row(
                p,
                "row-cache",
                "Edge cache warming",
                Some("Pre-hydrate assets before shifting traffic"),
                render_macos_switch(p, &s.edge_cache, &edge_opts(s), &edge_dispatch),
            ),
            mac_row(
                p,
                "row-autonomy",
                "Allow agent actions",
                Some("Turn off to block MCP and Source::Agent mutations"),
                render_macos_switch(p, &s.agent_autonomy, &autonomy_opts(s), &autonomy_dispatch),
            ),
            mac_row(
                p,
                "row-rating",
                "Release confidence",
                None,
                render_macos_rating(p, &s.rating, &rating_opts(s), &rating_dispatch),
            ),
        ],
    );

    col()
        .key("deployment-pane")
        .w_full()
        .gap(18.0)
        .child(target_section)
        .child(rollout_section)
        .child(safety_section)
}

fn topology_pane(s: &StudioState, p: Palette) -> El {
    let tree_dispatch = dispatch_copy::<StudioState, TreeView>(
        "service-tree",
        |s| &mut s.services,
        tree_opts,
    );
    let region_dispatch = dispatch_copy::<StudioState, TagMultiSelect>(
        "edge-regions",
        |s| &mut s.regions,
        region_opts,
    );
    let release_dispatch = dispatch_copy::<StudioState, InlineText>(
        "release-name",
        |s| &mut s.release_name,
        release_opts,
    );

    let d_all = std::rc::Rc::clone(&region_dispatch);
    let d_clr = std::rc::Rc::clone(&region_dispatch);

    let services_section = mac_section(
        p,
        "sec-services",
        "Services",
        Some(
            text(format!("{} selected", s.services.tree.checked_leaves.len()))
                .font(font::CAPTION)
                .color(p.text_secondary),
        ),
        [render_macos_tree(p, &s.services, &tree_opts(s), &tree_dispatch)],
    );

    let regions_section = mac_section(
        p,
        "sec-regions",
        "Edge Regions",
        Some(
            row()
                .center_y()
                .gap(4.0)
                .child(mac_quiet_button(p, "reg-all", "Select All", move |s, tx| {
                    d_all(s, MultiSelectAction::SelectAll, Source::Pointer, tx);
                }))
                .child(mac_quiet_button(p, "reg-clr", "Clear", move |s, tx| {
                    d_clr(s, MultiSelectAction::Clear, Source::Pointer, tx);
                })),
        ),
        [render_macos_region_tokens(
            p,
            &s.regions,
            &region_opts(s),
            &region_dispatch,
        )],
    );

    let release_section = mac_section(
        p,
        "sec-release",
        "Release",
        None,
        [mac_row(
            p,
            "row-codename",
            "Codename",
            Some("Click to edit inline; Save commits, Cancel restores"),
            render_macos_inline_text(p, &s.release_name, &release_opts(s), &release_dispatch),
        )],
    );

    col()
        .key("topology-pane")
        .w_full()
        .gap(18.0)
        .child(services_section)
        .child(regions_section)
        .child(release_section)
}

fn mcp_pane(s: &StudioState, p: Palette) -> El {
    let snap = build_agent_bridge().snapshot(s);
    let json_text = snap.to_pretty_json();

    let server_section = mac_section(
        p,
        "sec-mcp",
        "Local MCP Server",
        Some(
            row()
                .center_y()
                .gap(6.0)
                .child(
                    el().size(6.5, 6.5)
                        .radius(3.25)
                        .fill(if s.mcp_online { p.green } else { p.text_tertiary }),
                )
                .child(
                    text(if s.mcp_online { "Listening" } else { "Standby" })
                        .font(font::CAPTION)
                        .color(p.text_secondary),
                ),
        ),
        [
            mac_row(
                p,
                "mcp-endpoint",
                "Endpoint",
                None,
                text(s.mcp_endpoint.clone())
                    .font(font::MONO)
                    .color(p.text_secondary),
            ),
            mac_row(
                p,
                "mcp-tools",
                "Tools",
                None,
                text("snapshot · query · act · accept_staged · revert_staged")
                    .font(font::MONO_SM)
                    .color(p.text_secondary),
            ),
            mac_row(
                p,
                "mcp-simulate",
                "Simulate agent call",
                Some("Dispatches through AgentBridge with Source::Agent"),
                row()
                    .gap(6.0)
                    .child(mac_button(
                        p,
                        "sim-staging",
                        "Select Staging",
                        false,
                        |s: &mut StudioState, tx| {
                            let _ = s.mcp_act(
                                &[ActStep {
                                    target: "Target Environment".into(),
                                    action: "select".into(),
                                    args: vec![json!("staging")],
                                }],
                                tx,
                            );
                        },
                    ))
                    .child(mac_button(
                        p,
                        "sim-rollout",
                        "Set 75%",
                        false,
                        |s: &mut StudioState, tx| {
                            let _ = s.mcp_act(
                                &[ActStep {
                                    target: "Canary Rollout".into(),
                                    action: "setValue".into(),
                                    args: vec![json!(75)],
                                }],
                                tx,
                            );
                        },
                    )),
            ),
        ],
    );

    let activity_rows: Vec<El> = s
        .log
        .entries()
        .take(5)
        .map(|rec| {
            let meta = if let Some(by) = &rec.blocked_by {
                format!("Blocked · {by}")
            } else {
                format!("{} · {}", rec.source.as_str(), rec.reason)
            };
            mac_row(
                p,
                &format!("act-{}", rec.seq),
                &format!("{}  {}", rec.component_id, rec.summary),
                None,
                text(meta)
                    .font(font::CAPTION)
                    .color(if rec.accepted { p.text_secondary } else { p.red }),
            )
        })
        .collect();

    let activity_section = mac_section(
        p,
        "sec-activity",
        "Recent Activity",
        Some(
            text(format!("{} events", s.log.len()))
                .font(font::CAPTION)
                .color(p.text_secondary),
        ),
        activity_rows,
    );

    let snapshot_section = mac_section(
        p,
        "sec-snapshot",
        "Semantic Snapshot",
        Some(
            text(format!("{} primitives", snap.components.len()))
                .font(font::CAPTION)
                .color(p.text_secondary),
        ),
        [col()
            .w_full()
            .h(200.0)
            .padding(12.0)
            .scroll(ScrollSpec::default())
            .child(text(json_text).font(font::MONO_SM).color(p.text_secondary))],
    );

    col()
        .key("mcp-pane")
        .w_full()
        .gap(18.0)
        .child(server_section)
        .child(activity_section)
        .child(snapshot_section)
}

fn behaviors_pane(s: &StudioState, p: Palette) -> El {
    let entries = [
        (
            "RovingFocus",
            "Single Tab stop, arrows, Home/End, disabled skipping, RTL",
            format!("active: {}", s.env.value),
        ),
        (
            "FocusRecovery",
            "Nearest surviving sibling or container fallback on removal",
            "enabled".into(),
        ),
        (
            "Popup",
            "Popover/Dialog/Menu presets, anchored fit, Escape focus return",
            format!("open: {}", s.env.popup.open),
        ),
        (
            "Typeahead & fuzzy_score",
            "Idle-reset character buffer with ranked match spans",
            format!("buffer: \"{}\"", s.env.typeahead.buffer),
        ),
        (
            "Scrub & Commit",
            "Draft/commit drag, Shift fine-step, Escape cancel rollback",
            format!("{:.0}% · {:.0} ms", s.rollout.value(), s.response_ms.value()),
        ),
        (
            "Selection",
            "Single/multi/toggle modes, Shift-range, select all & clear",
            format!("{} regions", s.regions.selection.count()),
        ),
        (
            "TreeCollection",
            "Flattened visible rows & cascading tri-state checkboxes",
            format!("{} services", s.services.tree.checked_leaves.len()),
        ),
        (
            "InlineEdit",
            "In-place draft, commit on Enter, restore origin on Escape",
            s.release_name.value.clone(),
        ),
        (
            "UndoStack & StageChanges",
            "Source-scoped Agent undo & live preview confirmation",
            format!("{} snapshots", s.undo.len()),
        ),
        (
            "Typestate ARIA Slots",
            "Compile-time proof of roles, states, focus & keyboard handlers",
            "zero runtime cost".into(),
        ),
    ];

    let rows: Vec<El> = entries
        .into_iter()
        .enumerate()
        .map(|(i, (name, desc, val))| {
            mac_row(
                p,
                &format!("beh-{i}"),
                name,
                Some(desc),
                text(val).font(font::MONO_SM).color(p.text_secondary),
            )
        })
        .collect();

    mac_section(p, "sec-behaviors", "Composable Behaviors (ui-sdk-core)", None, rows)
}

pub fn view(s: &StudioState, cx: &mut Cx<StudioState>) -> El {
    let p = Palette::macos(s.dark_mode.checked);
    let mut layer = OverlayLayer::new();

    let pane = match s.tab.value.as_str() {
        "tree" => topology_pane(s, p),
        "mcp" => mcp_pane(s, p),
        "behaviors" => behaviors_pane(s, p),
        _ => deployment_pane(s, p, &mut layer),
    };

    let mut content = col()
        .key("workspace-tabs/panel")
        .role("tabpanel")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(26.0)
        .pb(24.0)
        .gap(16.0)
        .scroll(ScrollSpec::default());

    if let Some(bar) = staged_confirmation_bar(s, p) {
        content = content.child(bar);
    }
    content = content.child(pane);

    // Subtle hidden screen-reader live region for VoiceOver / AccessKit announcements.
    let announcer = text(s.announcement.clone())
        .key("live-announcer")
        .role("status")
        .live_region(LiveRegion::Polite)
        .size(0.0, 0.0)
        .opacity(0.0);

    let detail = col()
        .key("detail-pane")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .fill(p.window_bg)
        .child(toolbar(s, p))
        .child(content)
        .child(announcer);

    let split = row()
        .key("split-view")
        .w_full()
        .h_full()
        .fill(p.window_bg)
        .child(sidebar(s, p, cx.chrome_insets().top))
        .child(el().w(1.0).h_full().fill(p.separator).a11y_hidden())
        .child(detail);

    root_with_layer(split, layer)
}

fn main() {
    rune::prewarm_gpu();

    let spec = AppSpec::<StudioState> {
        scenes: &[
            ("picker-open", |s| {
                s.env.popup.open = true;
                s.env.roving.set_active("staging");
            }),
            ("tree-multi", |s| {
                s.tab = TabState::new("tree");
            }),
            ("staged", |s| {
                let mut tx = Tx::default();
                let steps = vec![
                    ActStep {
                        target: "Target Environment".into(),
                        action: "select".into(),
                        args: vec![json!("staging")],
                    },
                    ActStep {
                        target: "Canary Rollout".into(),
                        action: "setValue".into(),
                        args: vec![json!(75)],
                    },
                    ActStep {
                        target: "Release Confidence".into(),
                        action: "rate".into(),
                        args: vec![json!(5)],
                    },
                ];
                s.stage_proposal("Staging 75% Rollout", &steps, &mut tx);
            }),
            ("mcp", |s| {
                s.tab = TabState::new("mcp");
                s.mcp_online = true;
                s.mcp_requests = 4;
            }),
            ("light", |s| {
                s.dark_mode.checked = false;
                s.env = PickerState::new("staging");
                s.rollout = SliderState::new(75.0);
                s.rating = RatingState::new(5);
            }),
            ("behaviors", |s| {
                s.tab = TabState::new("behaviors");
            }),
        ],
        ..AppSpec::new("UI SDK Studio", (880.0, 620.0), StudioState::default, view)
    };

    let app = App::new(spec);
    let handle = app.handle();
    app.on_ready(move |_| {
        let cfg = McpConfig::default();
        match ui_sdk_mcp::spawn_for_app(handle.clone(), cfg) {
            Ok(server) => {
                let url = server.endpoint_url();
                eprintln!("ui-sdk-mcp listening on {url}");
                std::mem::forget(server);
                handle.update(move |s, _| {
                    s.mcp_endpoint = url;
                    s.mcp_online = true;
                });
            }
            Err(err) => {
                eprintln!("ui-sdk-mcp failed to bind: {err}");
            }
        }
    })
    .run();
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::sync::{Arc, Mutex};

    use super::*;
    use rune::{Env, Key, KeyEvent, Mods, Runtime};
    use ui_sdk_mcp::{McpConfig, spawn_for_runner};
    use ui_sdk_rune::testing::{Pattern, check_pattern};

    fn test_rt() -> Runtime<StudioState> {
        Runtime::new(
            StudioState::default(),
            view,
            (880.0, 620.0),
            Env {
                system_dark: true,
                scale: 2.0,
            },
        )
    }

    fn post_mcp(addr: std::net::SocketAddr, body: &Value) -> Value {
        let payload = serde_json::to_vec(body).unwrap();
        let mut stream = TcpStream::connect(addr).unwrap();
        let req = format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            payload.len()
        );
        stream.write_all(req.as_bytes()).unwrap();
        stream.write_all(&payload).unwrap();
        let mut resp = String::new();
        stream.read_to_string(&mut resp).unwrap();
        let (_, json_body) = resp.split_once("\r\n\r\n").unwrap();
        serde_json::from_str(json_body).unwrap()
    }

    #[test]
    fn all_seven_wai_aria_patterns_pass() {
        let mut rt = test_rt();
        check_pattern(&mut rt, "deploy-env", Pattern::SelectListbox).unwrap();
        check_pattern(&mut rt, "workspace-tabs", Pattern::Tabs).unwrap();
        check_pattern(&mut rt, "release-rating", Pattern::RadioGroup).unwrap();
        check_pattern(&mut rt, "canary-rollout", Pattern::Slider).unwrap();
        check_pattern(&mut rt, "auto-rollback", Pattern::Switch).unwrap();

        let (tx, ty) = rt.find("workspace-tabs/tab/tree").unwrap();
        rt.pointer_down(tx, ty);
        rt.pointer_up(tx, ty);
        rt.frame(1.0 / 60.0);
        check_pattern(&mut rt, "service-tree", Pattern::Tree).unwrap();
        check_pattern(&mut rt, "edge-regions", Pattern::MultiSelect).unwrap();
    }

    #[test]
    fn scrubbing_slider_and_pressing_escape_restores_value() {
        let mut rt = test_rt();
        rt.frame(0.0);
        let (x, y) = rt.find("canary-rollout/track").unwrap();
        rt.pointer_down(x + 60.0, y);
        rt.pointer_move(x + 80.0, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.rollout.value() > 45.0);

        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.rollout.value(), 45.0);
    }

    #[test]
    fn embedded_mcp_http_server_drives_and_stages_and_guards_app_end_to_end() {
        let state = Arc::new(Mutex::new(StudioState::default()));
        let state_exec = Arc::clone(&state);
        let exec = Arc::new(
            move |job: Box<dyn FnOnce(&mut StudioState, &mut Tx) + Send + 'static>| {
                let mut guard = state_exec.lock().unwrap();
                let mut tx = Tx::default();
                job(&mut guard, &mut tx);
            },
        );

        let server = spawn_for_runner(exec, McpConfig::on_port(0)).unwrap();
        let addr = server.addr();

        let init = post_mcp(addr, &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize" }));
        assert_eq!(init["result"]["protocolVersion"], "2025-03-26");

        let tools = post_mcp(addr, &json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }));
        assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 5);

        let snap = post_mcp(
            addr,
            &json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "snapshot", "arguments": {} } }),
        );
        assert_eq!(snap["result"]["isError"], false);
        assert!(snap["result"]["structuredContent"]["components"].as_array().unwrap().len() >= 9);

        let act = post_mcp(
            addr,
            &json!({
                "jsonrpc": "2.0",
                "id": 5,
                "method": "tools/call",
                "params": {
                    "name": "act",
                    "arguments": {
                        "steps": [
                            { "ref": "Target Environment", "action": "select", "args": ["staging"] },
                            { "ref": "Canary Rollout", "action": "setValue", "args": [80] },
                            { "ref": "Service Topology", "action": "toggleCheck", "args": ["core/billing"] },
                            { "ref": "Release Codename", "action": "setValue", "args": ["solstice-v3.0"] }
                        ]
                    }
                }
            }),
        );
        assert_eq!(act["result"]["isError"], false);
        {
            let s = state.lock().unwrap();
            assert_eq!(s.env.value, "staging");
            assert_eq!(s.rollout.value(), 80.0);
            assert!(s.services.tree.checked_leaves.contains("core/billing"));
            assert_eq!(s.release_name.value, "solstice-v3.0");
        }

        let staged = post_mcp(
            addr,
            &json!({
                "jsonrpc": "2.0",
                "id": 6,
                "method": "tools/call",
                "params": {
                    "name": "act",
                    "arguments": {
                        "stage": true,
                        "title": "Canary Trial",
                        "steps": [{ "ref": "Target Environment", "action": "select", "args": ["canary"] }]
                    }
                }
            }),
        );
        assert_eq!(staged["result"]["structuredContent"]["staged"], true);

        let rev = post_mcp(
            addr,
            &json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": "revert_staged", "arguments": {} } }),
        );
        assert_eq!(rev["result"]["structuredContent"]["reverted"], true);
        assert_eq!(state.lock().unwrap().env.value, "staging");

        state.lock().unwrap().agent_autonomy.checked = false;
        let blocked = post_mcp(
            addr,
            &json!({
                "jsonrpc": "2.0",
                "id": 8,
                "method": "tools/call",
                "params": {
                    "name": "act",
                    "arguments": {
                        "steps": [{ "ref": "Target Environment", "action": "select", "args": ["prod"] }]
                    }
                }
            }),
        );
        assert_eq!(blocked["result"]["structuredContent"]["steps"][0]["status"], "blocked");
        server.stop();
    }
}
