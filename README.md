# ui-sdk-rust

Framework-free behavioral UI primitives for Rust with compile-time WAI-ARIA typestate contracts, a native GPU renderer adapter for [Rune](https://github.com/anomalyco/rune), and an embedded Streamable HTTP **MCP / WebMCP** agent bridge.

Inspired by Vercel Labs' [`@ui-sdk`](https://ui-sdk.dev/docs/react), redesigned for Rust's value-owned state, pure `step -> Effects` transitions, and native GPU rendering.

<p align="center">
  <img src="snapshots/macos-dark.png" alt="UI SDK Studio — Dark" width="49%">
  <img src="snapshots/macos-light.png" alt="UI SDK Studio — Light" width="49%">
</p>
<p align="center">
  <img src="snapshots/macos-picker.png" alt="Anchored NSMenu Popover with Roving Focus & Typeahead" width="49%">
  <img src="snapshots/macos-topology.png" alt="Tri-state Service Tree, Multi-Select Regions & Inline Edit" width="49%">
</p>
<p align="center">
  <img src="snapshots/macos-staged.png" alt="Staged Agent Proposal Confirmation Bar" width="49%">
  <img src="snapshots/macos-mcp.png" alt="Embedded Streamable HTTP MCP Server" width="49%">
</p>

## Workspace Crates

| Crate | Description |
|---|---|
| [`crates/ui-sdk-core`](crates/ui-sdk-core) | Zero-renderer-dependency behavioral core: 12 composable behaviors, compile-time typestate WAI-ARIA `Slot` builders, `ChangePolicy` / `ChangeLog`, and 8 composed primitives. |
| [`crates/ui-sdk-rune`](crates/ui-sdk-rune) | Rune GPU renderer adapter: binds typestate `SlotSpec`s & `UiEffect`s to `rune::El`, `rune::Tx`, AccessKit, and anchored overlays; includes `AgentBridge` (`snapshot`, `query`, `act_batch`) and `check_pattern` WAI-ARIA verification on Rune's headless `Runtime`. |
| [`crates/ui-sdk-mcp`](crates/ui-sdk-mcp) | Embedded zero-dependency Streamable HTTP MCP JSON-RPC 2.0 server (`2025-03-26`) dispatching onto Rune's UI thread via `AppHandle::update`, plus shared WebMCP tool descriptors for `wasm32`. |
| [`apps/studio`](apps/studio) | Native macOS-styled showcase app exposing 10 live primitives over `http://127.0.0.1:7744/mcp`. |

---

## Behaviors (`ui-sdk-core::behaviors`)

Behaviors are pure, renderer-free state machines that operate on plain data structs you own.

### Roving Focus + Fuzzy Typeahead

Single Tab stop with Arrow/Home/End navigation, disabled-item skipping, RTL mirroring, and ranked fuzzy matching:

```rust
use ui_sdk_core::behaviors::{
    RovingFocus, RovingItem, RovingOutcome, RovingState,
    Typeahead, TypeaheadState, match_segments,
};
use ui_sdk_core::input::{Key, KeyEvent};

let items = [
    RovingItem::enabled("prod"),
    RovingItem::new("sandbox", true), // disabled — skipped automatically
    RovingItem::enabled("staging"),
];

let roving = RovingFocus::vertical().wrap(true);
let mut focus = RovingState { active: Some("prod".into()) };

// Arrow Down jumps straight over disabled "sandbox" -> "staging"
assert_eq!(
    roving.handle_key(&mut focus, &KeyEvent::simple(Key::Down), &items),
    RovingOutcome::Moved("staging".into()),
);

// Typeahead accumulates characters (resets after idle timeout) and ranks via fuzzy_score
let ta = Typeahead::default();
let mut ta_state = TypeaheadState::default();
let choices = [("prod", "Production", false), ("staging", "Staging", false)];

let hit = ta.handle_key(&mut ta_state, &KeyEvent::simple(Key::Char('s')).at(1.0), &choices);
assert_eq!(hit, Some("staging"));

// Highlight matched ranges in your renderer
assert_eq!(
    match_segments("stag", "Pre-Staging"),
    vec![("Pre-", false), ("Stag", true), ("ing", false)],
);
```

### Popup Lifecycle & Focus Return

Presets (`Popover`, `Dialog`, `Menu`, `Tooltip`) emit renderer-agnostic `UiEffect`s for focus entry and dismissal rules (Escape returns focus to the trigger; outside pointer press does not steal focus):

```rust
use ui_sdk_core::behaviors::{DismissReason, Popup, PopupPreset, PopupState};
use ui_sdk_core::effect::UiEffect;

let popup = Popup::new(PopupPreset::Popover);
let mut state = PopupState::default();

// Opening via keyboard queues FocusWhenShown with `:focus-visible` ring
let fx = popup.open(&mut state, Some("picker/item/prod".into()), true);
assert!(state.is_open());

// Closing via Escape emits UiEffect::ReturnFocus { key: "picker/trigger", ring: true }
let fx = popup.close(&mut state, "picker/trigger", DismissReason::Escape);
assert!(fx.iter().any(|e| matches!(e, UiEffect::ReturnFocus { ring: true, .. })));
```

### Continuous Scrubbing with Escape Rollback

Tracks live draft updates separately from commits and restores the pre-drag value if Escape is pressed mid-drag:

```rust
use ui_sdk_core::behaviors::{Scrub, ScrubOutcome, ScrubState};
use ui_sdk_core::input::{Key, KeyEvent};

let scrub = Scrub::new(0.0, 100.0, 5.0);
let mut state = ScrubState::new(45.0);

// Live drag preview (hold Shift -> fine_step)
scrub.begin_or_update_drag(&mut state, 0.80, false);
assert_eq!(state.value, 80.0);

// Pressing Escape mid-drag cancels and restores 45.0
assert_eq!(
    scrub.handle_key(&mut state, &KeyEvent::simple(Key::Escape)),
    ScrubOutcome::Cancelled { restored: 45.0 },
);
assert_eq!(state.value, 45.0);
```

### Tri-State Tree Collection

Flattens expanded branches into visible rows and automatically derives `Checked`, `Unchecked`, and `Mixed` (indeterminate) states across parent branches:

```rust
use ui_sdk_core::behaviors::{
    CheckState, TreeCollectionState, TreeNode,
    node_check_state, toggle_tree_checked, visible_tree_rows,
};

let nodes = vec![TreeNode::branch(
    "edge",
    "Edge Runtime",
    "2 workers",
    vec![
        TreeNode::leaf("edge/router", "Geo Router", "p99 4 ms"),
        TreeNode::leaf("edge/cache", "Asset Cache", "98.4% hit"),
    ],
)];

let mut state = TreeCollectionState::default();
state.expand("edge");

toggle_tree_checked(&nodes, &mut state, "edge/router");
assert_eq!(node_check_state(&nodes[0], &state.checked_leaves), CheckState::Mixed);

// Toggling the parent cascades down to check every descendant leaf
toggle_tree_checked(&nodes, &mut state, "edge");
assert_eq!(node_check_state(&nodes[0], &state.checked_leaves), CheckState::Checked);
assert_eq!(visible_tree_rows(&nodes, &state).len(), 3);
```

### Multi-Selection & Focus Recovery

```rust
use ui_sdk_core::behaviors::{Selection, SelectionState, recover_focus};

let regions = ["iad1", "sfo1", "fra1", "sin1", "hnd1"];
let sel = Selection::multi();
let mut state = SelectionState::default();

sel.press(&mut state, "sfo1", false, &regions);
sel.press(&mut state, "sin1", true, &regions); // Shift-click range extend
assert_eq!(state.ordered(&regions), vec!["sfo1", "fra1", "sin1"]);

// When the focused item is removed, pick the nearest surviving sibling (or container fallback)
assert_eq!(
    recover_focus(Some("fra1"), &regions, &["iad1", "sfo1", "sin1"], "region-list"),
    "sin1",
);
```

---

## Compile-Time Typestate WAI-ARIA Slots

Declaring a role enforces its required ARIA states, focus mode, activation, and keyboard handling **at compile time** via zero-sized marker types (`Missing` -> `Set`):

```rust
use ui_sdk_core::input::Key;
use ui_sdk_core::slot::{FocusMode, Slot};

// `Slot::option` will NOT expose `.build()` until `.focus(..)`, `.selected(..)`,
// AND `.press(..)` have all been provided:
let option_slot = Slot::option("env/item/prod")
    .label("Production")
    .focus(FocusMode::Roving { tab_stop: true })
    .selected(true)
    .press(MyAction::Select("prod".into()))
    .build();

// `Slot::listbox` will NOT compile without both `.keys(..)` and `.on_key(..)`:
let listbox_slot = Slot::listbox("env/content")
    .label("Target Environment")
    .keys(&[Key::Up, Key::Down, Key::Home, Key::End, Key::Escape])
    .on_key(|ev| Some(MyAction::KeyDown(ev.clone())))
    .build();
```

---

## Composing & Rendering Components in Rune (`ui-sdk-rune`)

Primitives stay headless in `ui-sdk-core` (`EnvPicker`, `SegmentedTabs`, `StarRating`, `ScrubSlider`, `ToggleSwitch`, `TreeView`, `TagMultiSelect`, `InlineText`). Your view supplies any Rune styling and binds behavior via `dispatch_copy` + `apply_slot`:

```rust
use rune::{Cx, El, col, el, row, text};
use ui_sdk_core::change::{ChangeLog, ChangePolicy};
use ui_sdk_core::primitives::{
    EnvPicker, PickerItem, PickerOptions, PickerState,
    ToggleSwitch, SwitchOptions, SwitchState,
};
use ui_sdk_core::Primitive;
use ui_sdk_rune::{OverlayLayer, SdkHost, apply_slot, dispatch_copy, root_with_layer};

const ENVS: &[PickerItem<'static>] = &[
    PickerItem::new("prod", "Production", "us-east-1"),
    PickerItem::new("staging", "Staging", "eu-central-1"),
    PickerItem::new("sandbox", "Sandbox", "local").disabled(true),
];

struct AppState {
    env: PickerState,
    auto_rollback: SwitchState,
    log: ChangeLog,
    announcement: String,
}

impl SdkHost for AppState {
    fn change_log_mut(&mut self) -> &mut ChangeLog { &mut self.log }
    fn set_announcement(&mut self, msg: String) { self.announcement = msg; }
}

fn env_opts(_: &AppState) -> PickerOptions<'static> {
    PickerOptions {
        id: "deploy-env",
        label: "Target Environment",
        items: ENVS,
        policy: ChangePolicy::allow_all(),
    }
}

fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let mut layer = OverlayLayer::new();

    // 1. Create a typed dispatcher projecting into `AppState::env`
    let dispatch = dispatch_copy::<AppState, EnvPicker>(
        "deploy-env",
        |s| &mut s.env,
        env_opts,
    );

    // 2. Build compile-time-verified slots from current state
    let slots = EnvPicker::slots(&s.env, &env_opts(s));

    // 3. Style the trigger however you like; `apply_slot` wires ARIA, focus & handlers
    let trigger = apply_slot(
        row().w(188.0).h(26.0).px(10.0).center_y().radius(6.5)
            .child(text(s.env.value.clone()).a11y_hidden()),
        slots.trigger,
        &dispatch,
    );

    // 4. Mount the anchored popup listbox into the top-level OverlayLayer when open
    if let Some(content_slot) = slots.content {
        let mut menu = col().w(220.0).padding(4.0).radius(9.0);
        for item in slots.items {
            let row_el = row().w_full().h(28.0).px(8.0).center_y()
                .child(text(item.item.label).a11y_hidden());
            menu = menu.child(apply_slot(row_el, item.slot, &dispatch));
        }
        layer.push(apply_slot(menu, content_slot, &dispatch));
    }

    root_with_layer(col().padding(24.0).child(trigger), layer)
}
```

---

## Exposing a Live App over MCP (`ui-sdk-mcp`)

Register your primitives in an `AgentBridge` and spawn the embedded Streamable HTTP MCP server inside `App::on_ready`. Every MCP tool call dispatches onto Rune's UI thread via `AppHandle::update`, animates the live GPU window on its springs, and respects `ChangePolicy`:

```rust
use rune::{App, AppSpec};
use ui_sdk_mcp::{McpConfig, spawn_for_app};
use ui_sdk_rune::agent::AgentBridge;

pub fn build_agent_bridge() -> AgentBridge<AppState> {
    let mut bridge = AgentBridge::new();
    bridge.register::<EnvPicker>("deploy-env", |s| &s.env, |s| &mut s.env, env_opts);
    bridge
}

fn main() {
    let app = App::new(AppSpec::new("Studio", (880.0, 620.0), AppState::default, view));
    let handle = app.handle();

    app.on_ready(move |_| {
        let server = spawn_for_app(handle.clone(), McpConfig::default())
            .expect("bind local MCP server");
        eprintln!("MCP listening on {}", server.endpoint_url());
        std::mem::forget(server);
    })
    .run();
}
```

### Automated WAI-ARIA Pattern Tests (`ui-sdk-rune::testing`)

Verify keyboard navigation, focus return, and AccessKit roles headlessly in `cargo test` with no display server:

```rust
use rune::{Env, Runtime};
use ui_sdk_rune::testing::{Pattern, check_pattern};

#[test]
fn picker_satisfies_wai_aria_listbox_contract() {
    let mut rt = Runtime::new(AppState::default(), view, (880.0, 620.0), Env::new(true, 2.0));
    check_pattern(&mut rt, "deploy-env", Pattern::SelectListbox).unwrap();
}
```

---

## Quick Start

```bash
# Run the native GPU studio app (starts MCP server on http://127.0.0.1:7744/mcp)
cargo run -p studio

# Run all behavior, WAI-ARIA check_pattern, and live TCP MCP JSON-RPC tests
cargo test --workspace

# Render any scene headlessly at 2x Retina
./target/debug/studio --snap out.png --scene picker-open --size 880x620 --scale 2 --settle
```

### Drive the Running App over MCP

While `studio` is running, any MCP client (or `curl`) can inspect and drive the live window:

```bash
# Inspect all mounted primitives
curl -s http://127.0.0.1:7744/snapshot | jq .

# Stage a multi-step agent proposal live on screen (shows Apply / Revert bar)
curl -s -X POST http://127.0.0.1:7744/mcp \
  -H 'Content-Type: application/json' \
  -d '{
    "jsonrpc": "2.0",
    "id": 1,
    "method": "tools/call",
    "params": {
      "name": "act",
      "arguments": {
        "stage": true,
        "title": "Staging 75% Rollout",
        "steps": [
          { "ref": "Target Environment", "action": "select", "args": ["staging"] },
          { "ref": "Canary Rollout", "action": "setValue", "args": [75] },
          { "ref": "Release Confidence", "action": "rate", "args": [5] }
        ]
      }
    }
  }' | jq .
```

Toggle **Allow agent actions** off inside the app to see `ChangePolicy` block `Source::Agent` mutations in real time.

## License

Apache-2.0
