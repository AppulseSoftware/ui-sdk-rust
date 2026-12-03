//! WebMCP bridge descriptor for `wasm32` Rune builds.
//!
//! On `wasm32`, a Rune web build calls `navigator.modelContext.registerTool(...)` using the exact
//! same [`crate::tool_definitions`] JSON schemas (`snapshot`, `query`, `act`, `accept_staged`,
//! `revert_staged`) as the native desktop Streamable HTTP MCP server.

use serde_json::Value;

/// Returns the WebMCP tool registration descriptors compatible with `navigator.modelContext.registerTool`.
pub fn webmcp_descriptors() -> Value {
    crate::tool_definitions()
}
