//! `ui-sdk-mcp`: Expose any running `ui-sdk-rune` app over **Model Context Protocol (MCP)**
//! (Streamable HTTP JSON-RPC 2.0 on desktop) and **WebMCP** (`navigator.modelContext` on `wasm32`).
//!
//! Exposes `@ui-sdk`'s semantic tool surface:
//! - `snapshot` — compact list of mounted primitives, values, and actions
//! - `query` — inspect one component's full choices/schema by `ref` or `label`
//! - `act` — execute a batch of `{ ref, action, args }` steps live on the running UI (with optional `stage: true`)
//! - `accept_staged` — accept the currently staged agent proposal
//! - `revert_staged` — revert the staged proposal (or undo the last `Source::Agent` edit)

pub mod server;
pub mod webmcp;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ui_sdk_core::agent::{AgentError, AgentSchema, AgentSnapshot};
use ui_sdk_rune::agent::{ActStep, BatchActResult};

/// Outcome of a staged proposal mutation (`act` with `stage: true`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StageResult {
    pub title: String,
    pub steps: Vec<ui_sdk_rune::agent::StepResult>,
    pub staged: bool,
    pub snapshot: AgentSnapshot,
}

/// Hook implemented by a Rune app state so the embedded MCP server can read/drive it safely
/// on Rune's UI thread via `AppHandle::update`.
pub trait McpTarget: 'static {
    fn mcp_snapshot(&self) -> AgentSnapshot;
    fn mcp_query(&self, ref_or_label: &str) -> Result<AgentSchema, AgentError>;
    fn mcp_act(&mut self, steps: &[ActStep], tx: &mut rune::Tx) -> BatchActResult;
    fn mcp_stage(&mut self, title: String, steps: &[ActStep], tx: &mut rune::Tx) -> StageResult;
    fn mcp_accept_staged(&mut self, tx: &mut rune::Tx) -> Value;
    fn mcp_revert_staged(&mut self, tx: &mut rune::Tx) -> Value;
    fn mcp_note_request(&mut self, _method: &str) {}
}

/// MCP `tools/list` definitions shared by the native HTTP server and `wasm32` WebMCP bridge.
pub fn tool_definitions() -> Value {
    json!({
        "tools": [
            {
                "name": "snapshot",
                "description": "Return a compact semantic snapshot of every UI primitive currently mounted in the app (refs, labels, values, and available actions).",
                "inputSchema": {
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }
            },
            {
                "name": "query",
                "description": "Inspect one UI primitive in full detail (including all closed choices/items and action argument schemas) by its `ref` id or accessible `label`.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "ref": { "type": "string", "description": "Component ref id or accessible label (e.g. \"Target Environment\" or \"deploy-env\")." }
                    },
                    "required": ["ref"]
                }
            },
            {
                "name": "act",
                "description": "Execute one or more typed actions on UI primitives in a single call. Routed through ChangePolicy with Source::Agent. Set `stage: true` to preview changes live on screen for human Accept/Revert confirmation.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "steps": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "ref": { "type": "string" },
                                    "action": { "type": "string" },
                                    "args": { "type": "array", "items": {} }
                                },
                                "required": ["ref", "action"]
                            }
                        },
                        "stage": { "type": "boolean", "description": "If true, stage changes as a live preview banner for user confirmation." },
                        "title": { "type": "string", "description": "Optional summary title when staging a proposal." }
                    },
                    "required": ["steps"]
                }
            },
            {
                "name": "accept_staged",
                "description": "Confirm and commit the currently staged agent proposal.",
                "inputSchema": {
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }
            },
            {
                "name": "revert_staged",
                "description": "Revert the currently staged agent proposal, or undo the most recent Source::Agent change.",
                "inputSchema": {
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }
            }
        ]
    })
}

pub use server::{McpConfig, McpServerHandle, dispatch_jsonrpc, spawn_for_app, spawn_for_runner};
