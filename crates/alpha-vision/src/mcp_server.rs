use crate::AlphaVisionRuntime;
use crate::platform::{CaptureTarget, DesktopAction, MouseButton, Rect};
use crate::safety::ActionExecutionContext;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::sync::Arc;

#[derive(Debug, Deserialize)]
struct JsonRpcIncoming {
    #[allow(dead_code)]
    jsonrpc: Option<String>,
    #[serde(default)]
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Option<Value>,
}

#[derive(Debug, Serialize)]
struct JsonRpcOutgoing {
    jsonrpc: &'static str,
    id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<JsonRpcErrorObj>,
}

#[derive(Debug, Serialize)]
struct JsonRpcErrorObj {
    code: i64,
    message: String,
}

pub struct McpDesktopServer {
    runtime: Arc<AlphaVisionRuntime>,
}

impl McpDesktopServer {
    pub fn new(runtime: Arc<AlphaVisionRuntime>) -> Self {
        Self { runtime }
    }

    pub fn tool_definitions() -> Value {
        json!([
            {
                "name": "desktop_observe",
                "description": "Capture an on-demand screenshot of the desktop, monitor, active window, or ROI with privacy redaction.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "target": { "type": "string", "enum": ["primary_monitor", "virtual_desktop", "active_window", "monitor", "window"], "default": "primary_monitor" },
                        "target_id": { "type": "string" },
                        "roi": {
                            "type": "object",
                            "properties": {
                                "x": { "type": "integer" },
                                "y": { "type": "integer" },
                                "width": { "type": "integer", "minimum": 1 },
                                "height": { "type": "integer", "minimum": 1 }
                            },
                            "required": ["x", "y", "width", "height"]
                        },
                        "include_image": { "type": "boolean", "default": true },
                        "actor": { "type": "string", "default": "mcp_client" }
                    }
                }
            },
            {
                "name": "desktop_act",
                "description": "Execute a safety-gated desktop action. Destructive actions enter REVIEWING and require physical user confirmation.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "agent_id": { "type": "string", "default": "mcp_client" },
                        "reference_frame_id": { "type": "integer" },
                        "expected_window_id": { "type": "integer" },
                        "expected_window_rect": {
                            "type": "object",
                            "properties": {
                                "x": { "type": "integer" },
                                "y": { "type": "integer" },
                                "width": { "type": "integer" },
                                "height": { "type": "integer" }
                            },
                            "required": ["x", "y", "width", "height"]
                        },
                        "destructive": { "type": "boolean", "default": false },
                        "action": { "type": "object" }
                    },
                    "required": ["action"]
                }
            },
            {
                "name": "desktop_get_windows",
                "description": "List visible windows and monitors with geometry and foreground status.",
                "inputSchema": { "type": "object", "properties": {} }
            },
            {
                "name": "desktop_get_session_status",
                "description": "Get current ALPHA VISION state machine, lease, privacy indicators, provider disclosure, and audit tail.",
                "inputSchema": { "type": "object", "properties": {} }
            },
            {
                "name": "desktop_pause",
                "description": "Pause the ALPHA VISION session and release any held inputs.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "reason": { "type": "string" } }
                }
            },
            {
                "name": "desktop_resume",
                "description": "Resume a PAUSED session (cannot bypass REVIEWING physical confirmation or STOPPED state).",
                "inputSchema": {
                    "type": "object",
                    "properties": { "actor": { "type": "string", "default": "mcp_client" } }
                }
            },
            {
                "name": "desktop_stop",
                "description": "Trigger emergency stop, release all held inputs, and halt the desktop session.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "reason": { "type": "string" } }
                }
            },
            {
                "name": "desktop_annotate",
                "description": "Add a visual bounding-box annotation onto the ALPHA VISION preview.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "label": { "type": "string" },
                        "x": { "type": "integer" },
                        "y": { "type": "integer" },
                        "width": { "type": "integer", "minimum": 1 },
                        "height": { "type": "integer", "minimum": 1 },
                        "color_hex": { "type": "string" },
                        "author": { "type": "string", "default": "mcp_client" }
                    },
                    "required": ["label", "x", "y", "width", "height"]
                }
            }
        ])
    }

    pub fn handle_line(&self, line: &str) -> Option<String> {
        let req: JsonRpcIncoming = match serde_json::from_str(line) {
            Ok(r) => r,
            Err(err) => {
                let out = JsonRpcOutgoing {
                    jsonrpc: "2.0",
                    id: Value::Null,
                    result: None,
                    error: Some(JsonRpcErrorObj {
                        code: -32700,
                        message: format!("Parse error: {err}"),
                    }),
                };
                return serde_json::to_string(&out).ok();
            }
        };

        let id = match req.id {
            Some(id) => id,
            None => return None, // JSON-RPC notification
        };

        let resp = match req.method.as_str() {
            "initialize" => Ok(json!({
                "protocolVersion": "2024-11-05",
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": {
                    "name": "alpha-vision-mcp",
                    "version": env!("CARGO_PKG_VERSION")
                }
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": Self::tool_definitions() })),
            "tools/call" => self.handle_tool_call(req.params.unwrap_or(Value::Null)),
            other => Err((-32601, format!("Method not found: {other}"))),
        };

        let out = match resp {
            Ok(result) => JsonRpcOutgoing {
                jsonrpc: "2.0",
                id,
                result: Some(result),
                error: None,
            },
            Err((code, message)) => JsonRpcOutgoing {
                jsonrpc: "2.0",
                id,
                result: None,
                error: Some(JsonRpcErrorObj { code, message }),
            },
        };
        serde_json::to_string(&out).ok()
    }

    fn handle_tool_call(&self, params: Value) -> Result<Value, (i64, String)> {
        let name = params
            .get("name")
            .and_then(|v| v.as_str())
            .ok_or((-32602, "missing tool `name`".to_string()))?;
        let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));

        match name {
            "desktop_observe" => {
                let actor = args
                    .get("actor")
                    .and_then(|v| v.as_str())
                    .unwrap_or("mcp_client");
                let target_str = args
                    .get("target")
                    .and_then(|v| v.as_str())
                    .unwrap_or("primary_monitor");
                let target = match target_str {
                    "primary_monitor" => CaptureTarget::PrimaryMonitor,
                    "virtual_desktop" => CaptureTarget::VirtualDesktop,
                    "active_window" => CaptureTarget::ActiveWindow,
                    "monitor" => {
                        let id = args
                            .get("target_id")
                            .and_then(|v| v.as_str())
                            .ok_or((-32602, "target_id required for monitor target".to_string()))?;
                        CaptureTarget::Monitor(id.to_string())
                    }
                    "window" => {
                        let id = args
                            .get("target_id")
                            .and_then(|v| v.as_u64())
                            .or_else(|| {
                                args.get("target_id")
                                    .and_then(|v| v.as_str())
                                    .and_then(|s| s.parse::<u64>().ok())
                            })
                            .ok_or((-32602, "numeric target_id required for window target".to_string()))?;
                        CaptureTarget::Window(id)
                    }
                    other => return Err((-32602, format!("invalid capture target `{other}`"))),
                };
                let roi = if let Some(r) = args.get("roi") {
                    Some(serde_json::from_value::<Rect>(r.clone()).map_err(|e| (-32602, e.to_string()))?)
                } else {
                    None
                };
                let include_image = args
                    .get("include_image")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                let frame = self
                    .runtime
                    .observe(actor, target, roi)
                    .map_err(|e| (-32000, e.to_string()))?;
                let meta = serde_json::to_value(&frame).map_err(|e| (-32000, e.to_string()))?;
                let mut content = vec![json!({
                    "type": "text",
                    "text": meta.to_string()
                })];
                if include_image {
                    content.push(json!({
                        "type": "image",
                        "data": STANDARD.encode(&frame.image_bytes),
                        "mimeType": frame.mime_type
                    }));
                }
                Ok(json!({ "content": content, "isError": false }))
            }
            "desktop_act" => {
                let agent_id = args
                    .get("agent_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("mcp_client")
                    .to_string();
                let action_val = args
                    .get("action")
                    .cloned()
                    .ok_or((-32602, "missing `action` object".to_string()))?;
                let action = parse_action_value(&action_val).map_err(|e| (-32602, e))?;
                let expected_window_rect = if let Some(r) = args.get("expected_window_rect") {
                    Some(serde_json::from_value::<Rect>(r.clone()).map_err(|e| (-32602, e.to_string()))?)
                } else {
                    None
                };
                let ctx = ActionExecutionContext {
                    agent_id,
                    reference_frame_id: args.get("reference_frame_id").and_then(|v| v.as_u64()),
                    expected_window_id: args.get("expected_window_id").and_then(|v| v.as_u64()),
                    expected_window_rect,
                    explicit_destructive: args
                        .get("destructive")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false),
                };
                // MCP calls NEVER receive a PhysicalApprovalToken (`None`).
                match self.runtime.act(action, ctx, None) {
                    Ok(state) => Ok(json!({
                        "content": [{ "type": "text", "text": json!({ "status": "ok", "state": state }).to_string() }],
                        "isError": false
                    })),
                    Err(err) => Ok(json!({
                        "content": [{ "type": "text", "text": json!({ "status": "blocked", "error": err.to_string() }).to_string() }],
                        "isError": true
                    })),
                }
            }
            "desktop_get_windows" => {
                let monitors = self.runtime.list_monitors().unwrap_or_default();
                let windows = self.runtime.list_windows().unwrap_or_default();
                Ok(json!({
                    "content": [{
                        "type": "text",
                        "text": json!({ "monitors": monitors, "windows": windows }).to_string()
                    }],
                    "isError": false
                }))
            }
            "desktop_get_session_status" => {
                let status = self.runtime.status();
                Ok(json!({
                    "content": [{
                        "type": "text",
                        "text": serde_json::to_string(&status).unwrap_or_default()
                    }],
                    "isError": false
                }))
            }
            "desktop_pause" => {
                let reason = args
                    .get("reason")
                    .and_then(|v| v.as_str())
                    .unwrap_or("paused via MCP");
                self.runtime.pause("mcp_client", reason);
                Ok(json!({
                    "content": [{ "type": "text", "text": json!({ "state": "PAUSED" }).to_string() }],
                    "isError": false
                }))
            }
            "desktop_resume" => {
                let actor = args
                    .get("actor")
                    .and_then(|v| v.as_str())
                    .unwrap_or("mcp_client");
                match self.runtime.resume(actor) {
                    Ok(()) => Ok(json!({
                        "content": [{ "type": "text", "text": json!({ "state": "IDLE" }).to_string() }],
                        "isError": false
                    })),
                    Err(err) => Ok(json!({
                        "content": [{ "type": "text", "text": json!({ "error": err.to_string() }).to_string() }],
                        "isError": true
                    })),
                }
            }
            "desktop_stop" => {
                let reason = args
                    .get("reason")
                    .and_then(|v| v.as_str())
                    .unwrap_or("stopped via MCP");
                self.runtime.emergency_stop("mcp_client", reason);
                Ok(json!({
                    "content": [{ "type": "text", "text": json!({ "state": "STOPPED" }).to_string() }],
                    "isError": false
                }))
            }
            "desktop_annotate" => {
                let label = args
                    .get("label")
                    .and_then(|v| v.as_str())
                    .ok_or((-32602, "missing `label`".to_string()))?
                    .to_string();
                let x = args.get("x").and_then(|v| v.as_i64()).ok_or((-32602, "missing `x`".to_string()))? as i32;
                let y = args.get("y").and_then(|v| v.as_i64()).ok_or((-32602, "missing `y`".to_string()))? as i32;
                let width = args.get("width").and_then(|v| v.as_i64()).ok_or((-32602, "missing `width`".to_string()))? as i32;
                let height = args.get("height").and_then(|v| v.as_i64()).ok_or((-32602, "missing `height`".to_string()))? as i32;
                if width <= 0 || height <= 0 {
                    return Err((-32602, "annotation width and height must be positive".to_string()));
                }
                let color_hex = args.get("color_hex").and_then(|v| v.as_str()).map(str::to_string);
                let author = args
                    .get("author")
                    .and_then(|v| v.as_str())
                    .unwrap_or("mcp_client")
                    .to_string();
                let ann = self.runtime.annotate(
                    label,
                    Rect { x, y, width, height },
                    color_hex,
                    author,
                );
                Ok(json!({
                    "content": [{ "type": "text", "text": serde_json::to_string(&ann).unwrap_or_default() }],
                    "isError": false
                }))
            }
            other => Err((-32602, format!("Unknown tool `{other}`"))),
        }
    }

    pub fn serve_stdio(&self) -> anyhow::Result<()> {
        let stdin = std::io::stdin();
        let stdout = std::io::stdout();
        let mut out = stdout.lock();
        for line in stdin.lock().lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            if let Some(reply) = self.handle_line(&line) {
                writeln!(out, "{reply}")?;
                out.flush()?;
            }
        }
        Ok(())
    }
}

pub fn parse_action_value(val: &Value) -> Result<DesktopAction, String> {
    if let Ok(parsed) = serde_json::from_value::<DesktopAction>(val.clone()) {
        return Ok(parsed);
    }
    let kind = val
        .get("kind")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "action object missing `kind`".to_string())?;
    match kind {
        "click" => Ok(DesktopAction::Click {
            x: val.get("x").and_then(|v| v.as_i64()).ok_or("missing x")? as i32,
            y: val.get("y").and_then(|v| v.as_i64()).ok_or("missing y")? as i32,
            button: match val.get("button").and_then(|v| v.as_str()).unwrap_or("left") {
                "right" => MouseButton::Right,
                "middle" => MouseButton::Middle,
                _ => MouseButton::Left,
            },
            double: val.get("double").and_then(|v| v.as_bool()).unwrap_or(false),
        }),
        _ => Err(format!("invalid action payload for kind `{kind}`")),
    }
}
