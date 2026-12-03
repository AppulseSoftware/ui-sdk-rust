//! Embedded zero-dependency Streamable HTTP MCP JSON-RPC 2.0 server (`std::net::TcpListener`).
//!
//! Dispatches every tool call onto Rune's UI thread via `AppHandle::update`, waits synchronously
//! for the UI thread reply, and returns a standard MCP JSON-RPC 2.0 response.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use rune::{AppHandle, Tx};
use serde_json::{Value, json};
use ui_sdk_rune::agent::ActStep;

use crate::{McpTarget, tool_definitions};

/// Configuration for the local MCP HTTP server.
#[derive(Clone, Debug)]
pub struct McpConfig {
    pub bind_addr: String,
    pub bearer_token: Option<String>,
    pub server_name: String,
    pub timeout: Duration,
}

impl Default for McpConfig {
    fn default() -> Self {
        let port = std::env::var("UI_SDK_MCP_PORT")
            .ok()
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(7744);
        Self {
            bind_addr: format!("127.0.0.1:{port}"),
            bearer_token: std::env::var("UI_SDK_MCP_TOKEN").ok(),
            server_name: "ui-sdk-mcp".into(),
            timeout: Duration::from_secs(3),
        }
    }
}

impl McpConfig {
    pub fn on_port(port: u16) -> Self {
        Self {
            bind_addr: format!("127.0.0.1:{port}"),
            ..Self::default()
        }
    }

    pub fn with_token(mut self, token: impl Into<String>) -> Self {
        self.bearer_token = Some(token.into());
        self
    }
}

/// Handle to a running embedded MCP server. Dropping or calling `stop()` shuts it down cleanly.
pub struct McpServerHandle {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
}

impl McpServerHandle {
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn endpoint_url(&self) -> String {
        format!("http://{}/mcp", self.addr)
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.addr);
    }
}

/// Abstraction over how a request executes on the UI thread (`AppHandle<S>` in production,
/// or a `Mutex<S>` runner in headless tests).
pub type UiExecutor<S> = Arc<dyn Fn(Box<dyn FnOnce(&mut S, &mut Tx) + Send + 'static>) + Send + Sync>;

/// Spawn an embedded MCP server bound to a live Rune [`AppHandle<S>`].
pub fn spawn_for_app<S: McpTarget>(
    handle: AppHandle<S>,
    config: McpConfig,
) -> std::io::Result<McpServerHandle> {
    let exec: UiExecutor<S> = Arc::new(move |job| {
        handle.update(move |s, tx| job(s, tx));
    });
    spawn_for_runner(exec, config)
}

/// Spawn an embedded MCP server using a custom UI-thread executor (used by tests & non-window hosts).
pub fn spawn_for_runner<S: McpTarget>(
    exec: UiExecutor<S>,
    config: McpConfig,
) -> std::io::Result<McpServerHandle> {
    let listener = TcpListener::bind(&config.bind_addr)?;
    let addr = listener.local_addr()?;
    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = Arc::clone(&stop);

    thread::Builder::new()
        .name("ui-sdk-mcp".into())
        .spawn(move || {
            for incoming in listener.incoming() {
                if stop_flag.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(stream) = incoming else { continue };
                let exec = Arc::clone(&exec);
                let cfg = config.clone();
                thread::spawn(move || {
                    let _ = handle_connection(stream, &exec, &cfg);
                });
            }
        })?;

    Ok(McpServerHandle { addr, stop })
}

fn handle_connection<S: McpTarget>(
    mut stream: TcpStream,
    exec: &UiExecutor<S>,
    cfg: &McpConfig,
) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut reader = BufReader::new(stream.try_clone()?);

    let mut req_line = String::new();
    if reader.read_line(&mut req_line)? == 0 {
        return Ok(());
    }
    let parts: Vec<&str> = req_line.split_whitespace().collect();
    if parts.len() < 2 {
        return write_http(&mut stream, 400, "Bad Request", &json!({ "error": "malformed request" }));
    }
    let method = parts[0];
    let path = parts[1];

    let mut content_length: usize = 0;
    let mut auth_header: Option<String> = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            if key == "content-length" {
                content_length = val.parse().unwrap_or(0);
            } else if key == "authorization" {
                auth_header = Some(val.to_owned());
            }
        }
    }

    if method == "OPTIONS" {
        return write_cors_preflight(&mut stream);
    }

    if let Some(expected) = &cfg.bearer_token {
        let expected_hdr = format!("Bearer {expected}");
        if auth_header.as_deref() != Some(expected_hdr.as_str()) {
            return write_http(
                &mut stream,
                401,
                "Unauthorized",
                &json!({ "error": "missing or invalid Bearer token" }),
            );
        }
    }

    match (method, path) {
        ("GET", "/health") => write_http(
            &mut stream,
            200,
            "OK",
            &json!({
                "ok": true,
                "protocol": "mcp-streamable-http",
                "version": "2025-03-26",
                "server": cfg.server_name,
            }),
        ),
        ("GET", "/snapshot") => {
            let snap = run_on_ui(exec, cfg.timeout, |s, _| {
                s.mcp_note_request("GET /snapshot");
                serde_json::to_value(s.mcp_snapshot()).unwrap_or_else(|_| json!({}))
            });
            match snap {
                Ok(v) => write_http(&mut stream, 200, "OK", &v),
                Err(e) => write_http(&mut stream, 504, "Gateway Timeout", &json!({ "error": e })),
            }
        }
        ("POST", "/mcp") => {
            let mut body = vec![0u8; content_length.min(1024 * 1024)];
            if content_length > 0 {
                reader.read_exact(&mut body)?;
            }
            let payload: Value = match serde_json::from_slice(&body) {
                Ok(v) => v,
                Err(e) => {
                    return write_http(
                        &mut stream,
                        400,
                        "Bad Request",
                        &json!({
                            "jsonrpc": "2.0",
                            "id": Value::Null,
                            "error": { "code": -32700, "message": format!("parse error: {e}") }
                        }),
                    );
                }
            };

            match dispatch_jsonrpc(exec, cfg, &payload) {
                Some(resp) => write_http(&mut stream, 200, "OK", &resp),
                None => write_accepted(&mut stream),
            }
        }
        _ => write_http(
            &mut stream,
            404,
            "Not Found",
            &json!({ "error": format!("unknown route {method} {path}") }),
        ),
    }
}

/// Dispatch one MCP JSON-RPC 2.0 message against `exec`. Returns `None` for notifications.
pub fn dispatch_jsonrpc<S: McpTarget>(
    exec: &UiExecutor<S>,
    cfg: &McpConfig,
    req: &Value,
) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    // Notifications (no `id`) receive 202 Accepted with no JSON-RPC body.
    if id.is_none() && method.starts_with("notifications/") {
        return None;
    }
    let id = id.unwrap_or(Value::Null);

    match method {
        "initialize" => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "protocolVersion": "2025-03-26",
                "capabilities": {
                    "tools": { "listChanged": false }
                },
                "serverInfo": {
                    "name": cfg.server_name,
                    "version": "0.1.0"
                }
            }
        })),
        "ping" => Some(json!({ "jsonrpc": "2.0", "id": id, "result": {} })),
        "tools/list" => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": tool_definitions()
        })),
        "tools/call" => {
            let tool_name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let tool_res = call_tool(exec, cfg.timeout, tool_name, args);
            match tool_res {
                Ok(structured) => {
                    let pretty = serde_json::to_string_pretty(&structured)
                        .unwrap_or_else(|_| structured.to_string());
                    Some(json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{ "type": "text", "text": pretty }],
                            "structuredContent": structured,
                            "isError": false
                        }
                    }))
                }
                Err(msg) => Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{ "type": "text", "text": msg }],
                        "isError": true
                    }
                })),
            }
        }
        other => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32601, "message": format!("method not found: {other}") }
        })),
    }
}

fn call_tool<S: McpTarget>(
    exec: &UiExecutor<S>,
    timeout: Duration,
    name: &str,
    args: Value,
) -> Result<Value, String> {
    match name {
        "snapshot" => run_on_ui(exec, timeout, |s, _| {
            s.mcp_note_request("tools/call snapshot");
            serde_json::to_value(s.mcp_snapshot()).unwrap_or_else(|_| json!({}))
        }),
        "query" => {
            let target = args
                .get("ref")
                .and_then(Value::as_str)
                .ok_or_else(|| "missing string argument `ref`".to_owned())?
                .to_owned();
            run_on_ui(exec, timeout, move |s, _| {
                s.mcp_note_request("tools/call query");
                match s.mcp_query(&target) {
                    Ok(schema) => Ok(serde_json::to_value(schema).unwrap_or_else(|_| json!({}))),
                    Err(e) => Err(e.to_string()),
                }
            })?
        }
        "act" => {
            let steps: Vec<ActStep> = serde_json::from_value(
                args.get("steps").cloned().unwrap_or_else(|| json!([])),
            )
            .map_err(|e| format!("invalid `steps` array: {e}"))?;
            let stage = args.get("stage").and_then(Value::as_bool).unwrap_or(false);
            let title = args
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("Staged Agent Proposal")
                .to_owned();
            run_on_ui(exec, timeout, move |s, tx| {
                s.mcp_note_request(if stage {
                    "tools/call act (stage)"
                } else {
                    "tools/call act"
                });
                if stage {
                    let res = s.mcp_stage(title, &steps, tx);
                    serde_json::to_value(res).unwrap_or_else(|_| json!({}))
                } else {
                    let res = s.mcp_act(&steps, tx);
                    serde_json::to_value(res).unwrap_or_else(|_| json!({}))
                }
            })
        }
        "accept_staged" => run_on_ui(exec, timeout, |s, tx| {
            s.mcp_note_request("tools/call accept_staged");
            s.mcp_accept_staged(tx)
        }),
        "revert_staged" => run_on_ui(exec, timeout, |s, tx| {
            s.mcp_note_request("tools/call revert_staged");
            s.mcp_revert_staged(tx)
        }),
        other => Err(format!("unknown tool `{other}`")),
    }
}

fn run_on_ui<S: McpTarget, R: Send + 'static>(
    exec: &UiExecutor<S>,
    timeout: Duration,
    f: impl FnOnce(&mut S, &mut Tx) -> R + Send + 'static,
) -> Result<R, String> {
    let (tx_reply, rx_reply) = mpsc::sync_channel(1);
    exec(Box::new(move |state, tx| {
        let out = f(state, tx);
        let _ = tx_reply.send(out);
    }));
    rx_reply
        .recv_timeout(timeout)
        .map_err(|_| "UI thread did not respond within timeout".to_owned())
}

fn write_http(stream: &mut TcpStream, status: u16, reason: &str, body: &Value) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(body).unwrap_or_default();
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: application/json\r\n\
         Content-Length: {}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Headers: content-type, authorization, mcp-session-id\r\n\
         Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
         Connection: close\r\n\r\n",
        bytes.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(&bytes)?;
    stream.flush()
}

fn write_accepted(stream: &mut TcpStream) -> std::io::Result<()> {
    stream.write_all(
        b"HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
    )?;
    stream.flush()
}

fn write_cors_preflight(stream: &mut TcpStream) -> std::io::Result<()> {
    stream.write_all(
        b"HTTP/1.1 204 No Content\r\n\
          Access-Control-Allow-Origin: *\r\n\
          Access-Control-Allow-Headers: content-type, authorization, mcp-session-id\r\n\
          Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
          Content-Length: 0\r\n\
          Connection: close\r\n\r\n",
    )?;
    stream.flush()
}
