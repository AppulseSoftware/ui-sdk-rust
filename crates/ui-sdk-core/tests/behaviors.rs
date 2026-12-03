use serde_json::json;
use ui_sdk_core::behaviors::{
    CheckState, DismissReason, InlineEdit, InlineEditOutcome, InlineEditState, Popup, PopupPreset,
    PopupState, RovingFocus, RovingItem, RovingOutcome, RovingState, Scrub, ScrubOutcome,
    ScrubState, Selection, SelectionState, Shortcut, ShortcutRegistry, TreeCollectionState,
    TreeNode, Typeahead, TypeaheadState, UndoStack, fuzzy_score, match_segments, node_check_state,
    recover_focus, toggle_tree_checked, visible_tree_rows,
};
use ui_sdk_core::change::{ChangeOutcome, ChangePolicy, Source};
use ui_sdk_core::effect::UiEffect;
use ui_sdk_core::input::{Key, KeyEvent, Modifiers};
use ui_sdk_core::primitives::{
    EnvPicker, PickerItem, PickerOptions, PickerReason, PickerState, RatingAction, RatingOptions,
    RatingState, ScrubSlider, SegmentedTabs, SliderOptions, SliderState, StarRating, SwitchAction,
    SwitchOptions, SwitchState, TabAction, TabActivation, TabItem, TabOptions, TabState,
    ToggleSwitch,
};
use ui_sdk_core::Primitive;

#[test]
fn roving_skips_disabled_and_wraps_and_respects_rtl() {
    let items = [
        RovingItem::enabled("a"),
        RovingItem::new("b", true),
        RovingItem::enabled("c"),
    ];
    let roving = RovingFocus::horizontal().wrap(true);
    let mut state = RovingState {
        active: Some("a".into()),
    };

    assert_eq!(
        roving.handle_key(&mut state, &KeyEvent::simple(Key::Right), &items),
        RovingOutcome::Moved("c".into())
    );
    assert_eq!(
        roving.handle_key(&mut state, &KeyEvent::simple(Key::Right), &items),
        RovingOutcome::Moved("a".into())
    );

    // RTL flips Left/Right.
    let mut rtl_right = KeyEvent::simple(Key::Right);
    rtl_right.rtl = true;
    assert_eq!(
        roving.handle_key(&mut state, &rtl_right, &items),
        RovingOutcome::Moved("c".into())
    );
}

#[test]
fn typeahead_and_fuzzy_score_rank_prefixes_highest() {
    assert!(fuzzy_score("pro", "Production").unwrap() > fuzzy_score("pro", "Pre-Prod").unwrap());
    assert!(fuzzy_score("stg", "Staging").is_some());
    assert!(fuzzy_score("xyz", "Staging").is_none());

    let items = [
        ("prod", "Production", false),
        ("staging", "Staging", false),
        ("preview", "Preview", false),
    ];
    let ta = Typeahead::default();
    let mut state = TypeaheadState::default();
    assert_eq!(
        ta.handle_key(&mut state, &KeyEvent::simple(Key::Char('p')).at(1.0), &items),
        Some("prod")
    );
    assert_eq!(
        ta.handle_key(&mut state, &KeyEvent::simple(Key::Char('r')).at(1.1), &items),
        Some("prod")
    );
    assert_eq!(
        ta.handle_key(&mut state, &KeyEvent::simple(Key::Char('e')).at(1.2), &items),
        Some("preview")
    );
}

#[test]
fn popup_returns_focus_on_escape_but_not_outside_press() {
    let popup = Popup::new(PopupPreset::Popover);
    let mut state = PopupState::default();
    let fx = popup.open(&mut state, Some("picker/item/prod".into()), true);
    assert!(state.is_open());
    assert!(fx
        .iter()
        .any(|e| matches!(e, UiEffect::FocusWhenShown { key, ring: true } if key == "picker/item/prod")));

    let fx = popup.close(&mut state, "picker/trigger", DismissReason::Escape);
    assert!(!state.is_open());
    assert!(fx
        .iter()
        .any(|e| matches!(e, UiEffect::ReturnFocus { key, ring: true } if key == "picker/trigger")));

    popup.open(&mut state, None, false);
    let fx = popup.close(&mut state, "picker/trigger", DismissReason::OutsidePress);
    assert!(fx.is_empty());
}

#[test]
fn scrub_slider_escape_restores_pre_drag_value() {
    let scrub = Scrub::new(0.0, 100.0, 5.0);
    let mut state = ScrubState::new(25.0);

    assert_eq!(
        scrub.begin_or_update_drag(&mut state, 0.8, false),
        ScrubOutcome::Draft {
            previous: 25.0,
            value: 80.0
        }
    );
    assert_eq!(state.value, 80.0);

    // Pressing Escape mid-drag cancels and restores 25.0.
    assert_eq!(
        scrub.handle_key(&mut state, &KeyEvent::simple(Key::Escape)),
        ScrubOutcome::Cancelled { restored: 25.0 }
    );
    assert_eq!(state.value, 25.0);
    assert!(!state.is_scrubbing());
}

#[test]
fn env_picker_policy_blocks_agent_when_autonomy_disabled() {
    let items = [
        PickerItem::new("prod", "Production", "us-east-1"),
        PickerItem::new("staging", "Staging", "eu-central-1"),
    ];
    let mut state = PickerState::new("prod");

    let human_only = PickerOptions {
        id: "env",
        label: "Environment",
        items: &items,
        policy: ChangePolicy::human_only(),
    };
    let action = EnvPicker::agent_invoke("env", "select", &[json!("staging")]).unwrap();
    let out = EnvPicker::step(&mut state, &human_only, action.clone(), Source::Agent);
    assert!(matches!(out.change, ChangeOutcome::Blocked { .. }));
    assert_eq!(state.value, "prod");

    let allow_all = PickerOptions {
        policy: ChangePolicy::allow_all(),
        ..human_only
    };
    let out = EnvPicker::step(&mut state, &allow_all, action, Source::Agent);
    assert!(matches!(
        out.change,
        ChangeOutcome::Accepted(c) if c.value == "staging" && c.reason == PickerReason::Agent && c.source == Source::Agent
    ));
    assert_eq!(state.value, "staging");
}

#[test]
fn star_rating_tabs_slider_and_switch_primitives_work_end_to_end() {
    // StarRating
    let mut rating = RatingState::new(3);
    let ropts = RatingOptions {
        id: "quality",
        label: "Release Quality",
        policy: ChangePolicy::allow_all(),
    };
    StarRating::step(
        &mut rating,
        &ropts,
        RatingAction::KeyDown(KeyEvent::simple(Key::Right)),
        Source::Keyboard,
    );
    assert_eq!(rating.value, 4);
    let rslots = StarRating::slots(&rating, &ropts);
    assert_eq!(rslots.stars.len(), 5);
    assert!(rslots.stars[3].checked);

    // SegmentedTabs
    let tab_items = [TabItem::new("design", "Design"), TabItem::new("deploy", "Deploy")];
    let mut tabs = TabState::new("design");
    let topts = TabOptions {
        id: "nav",
        label: "Workspace",
        items: &tab_items,
        activation: TabActivation::Automatic,
        policy: ChangePolicy::allow_all(),
    };
    SegmentedTabs::step(
        &mut tabs,
        &topts,
        TabAction::KeyDown(KeyEvent::simple(Key::Right)),
        Source::Keyboard,
    );
    assert_eq!(tabs.value, "deploy");

    // ScrubSlider
    let mut slider = SliderState::new(40.0);
    let sopts = SliderOptions {
        id: "rollout",
        label: "Canary Rollout",
        unit: "%",
        min: 0.0,
        max: 100.0,
        step: 5.0,
        policy: ChangePolicy::allow_all(),
    };
    let act = ScrubSlider::agent_invoke("rollout", "setValue", &[json!(75)]).unwrap();
    ScrubSlider::step(&mut slider, &sopts, act, Source::Agent);
    assert_eq!(slider.value(), 75.0);

    // ToggleSwitch
    let mut sw = SwitchState::new(false);
    let swopts = SwitchOptions {
        id: "edge",
        label: "Edge Cache",
        description: None,
        disabled: false,
        policy: ChangePolicy::allow_all(),
    };
    ToggleSwitch::step(&mut sw, &swopts, SwitchAction::Toggle, Source::Pointer);
    assert!(sw.checked);
}

#[test]
fn selection_shift_range_and_focus_recovery_and_match_segments() {
    let items = ["iad1", "sfo1", "fra1", "sin1", "hnd1"];
    let sel = Selection::multi();
    let mut st = SelectionState::default();
    assert!(sel.press(&mut st, "sfo1", false, &items));
    assert!(sel.press(&mut st, "sin1", true, &items));
    assert_eq!(st.ordered(&items), vec!["sfo1", "fra1", "sin1"]);

    // Focus recovery picks next surviving sibling, else previous, else fallback.
    assert_eq!(
        recover_focus(Some("fra1"), &items, &["iad1", "sfo1", "sin1"], "fallback"),
        "sin1"
    );
    assert_eq!(
        recover_focus(Some("hnd1"), &items, &["iad1", "sfo1"], "fallback"),
        "sfo1"
    );
    assert_eq!(recover_focus(Some("iad1"), &items, &[], "fallback"), "fallback");

    // Match segments highlight exact matched substring.
    let segs = match_segments("stag", "Pre-Staging");
    assert_eq!(segs, vec![("Pre-", false), ("Stag", true), ("ing", false)]);
}

#[test]
fn tree_collection_cascading_tristate_and_inline_edit_and_shortcuts_and_undo() {
    let nodes = vec![TreeNode::branch(
        "edge",
        "Edge",
        "",
        vec![
            TreeNode::leaf("edge/a", "A", ""),
            TreeNode::leaf("edge/b", "B", ""),
        ],
    )];
    let mut st = TreeCollectionState::default();
    st.expand("edge");
    assert_eq!(visible_tree_rows(&nodes, &st).len(), 3);

    // Checking one leaf makes parent Mixed; checking parent checks all leaves.
    toggle_tree_checked(&nodes, &mut st, "edge/a");
    assert_eq!(node_check_state(&nodes[0], &st.checked_leaves), CheckState::Mixed);
    toggle_tree_checked(&nodes, &mut st, "edge");
    assert_eq!(node_check_state(&nodes[0], &st.checked_leaves), CheckState::Checked);
    assert_eq!(st.checked_leaves.len(), 2);

    // InlineEdit commit & Escape cancel.
    let ed = InlineEdit { allow_empty: false };
    let mut es = InlineEditState::new("v1");
    ed.start(&mut es);
    ed.set_draft(&mut es, "v2");
    assert_eq!(
        ed.commit(&mut es),
        InlineEditOutcome::Committed {
            previous: "v1".into(),
            value: "v2".into()
        }
    );
    ed.start(&mut es);
    ed.set_draft(&mut es, "abandoned");
    ed.cancel(&mut es);
    assert_eq!(es.value, "v2");

    // Shortcuts respect text focus and modal overlays.
    let reg = ShortcutRegistry::new().register(Shortcut::cmd("palette", "Command Palette", 'k'));
    let cmd_k = KeyEvent {
        key: Key::Char('k'),
        mods: Modifiers {
            cmd: true,
            ..Modifiers::none()
        },
        time_secs: 0.0,
        rtl: false,
    };
    assert_eq!(reg.resolve(&cmd_k, false, false), Some("palette"));
    assert_eq!(reg.resolve(&cmd_k, true, false), None);
    assert_eq!(reg.resolve(&cmd_k, false, true), None);

    // Source-scoped UndoStack undoes only Agent without clobbering earlier entries.
    let mut undo = UndoStack::with_capacity(8);
    undo.record(Source::Pointer, "human edit", 1);
    undo.record(Source::Agent, "agent edit", 2);
    let (label, prev) = undo.undo_by_source(Source::Agent, 3).unwrap();
    assert_eq!(label, "agent edit");
    assert_eq!(prev, 2);
    assert!(!undo.can_undo_source(Source::Agent));
    assert!(undo.can_undo_source(Source::Pointer));
}
