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
| [`crates/ui-sdk-core`](crates/ui-sdk-core) | Zero-renderer-dependency behavioral core: 12 composable behaviors (`RovingFocus`, `FocusRecovery`, `Popup`, `Typeahead`, `fuzzy_score` / `match_segments`, `Scrub` / `Commit`, `Selection`, `TreeCollection` + tri-state checkboxes, `InlineEdit`, `Shortcuts`, `UndoStack` + `StagedProposal`), compile-time typestate WAI-ARIA `Slot` builders, `ChangePolicy` / `ChangeLog`, and 8 composed primitives. |
| [`crates/ui-sdk-rune`](crates/ui-sdk-rune) | Rune GPU renderer adapter: binds typestate `SlotSpec`s & `UiEffect`s to `rune::El`, `rune::Tx`, AccessKit, and anchored overlays; includes `AgentBridge` (`snapshot`, `query`, `act_batch`) and `check_pattern` WAI-ARIA pattern verification on Rune's headless `Runtime`. |
| [`crates/ui-sdk-mcp`](crates/ui-sdk-mcp) | Embedded zero-dependency Streamable HTTP MCP JSON-RPC 2.0 server (`2025-03-26`) dispatching onto Rune's UI thread via `AppHandle::update`, plus shared WebMCP tool descriptors for `wasm32`. |
| [`apps/studio`](apps/studio) | Native macOS-styled showcase app exposing 10 live primitives over `http://127.0.0.1:7744/mcp`. |

## Quick Start

```bash
# Run the native GPU studio app (starts MCP server on http://127.0.0.1:7744/mcp)
cargo run -p studio

# Run all behavior, WAI-ARIA check_pattern, and live TCP MCP JSON-RPC tests
cargo test --workspace

# Render any scene headlessly at 2x Retina
./target/debug/studio --snap out.png --scene picker-open --size 880x620 --scale 2 --settle
```

## Drive the Running App over MCP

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
