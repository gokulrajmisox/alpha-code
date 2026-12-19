use super::{Tool, ToolContext, ToolOutput};
use alpha_vision::AlphaVisionRuntime;
use alpha_vision::config::AlphaVisionConfig;
use alpha_vision::mcp_server::parse_action_value;
use alpha_vision::platform::{CaptureTarget, Rect};
use alpha_vision::safety::ActionExecutionContext;
use anyhow::Result;
use async_trait::async_trait;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::{Arc, OnceLock};

pub(crate) fn enabled() -> bool {
    if let Ok(v) = alpha_env::var("ALPHA_VISION_ENABLED") {
        return matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes");
    }
    crate::config::Config::load().vision.enabled
}

pub(crate) fn shared_runtime() -> &'static Arc<AlphaVisionRuntime> {
    static RT: OnceLock<Arc<AlphaVisionRuntime>> = OnceLock::new();
    RT.get_or_init(|| {
        let cfg = AlphaVisionConfig::from_vision_config(&crate::config::Config::load().vision);
        Arc::new(AlphaVisionRuntime::new_native(cfg))
    })
}

pub struct AlphaVisionTool;

impl AlphaVisionTool {
    pub fn new() -> Self {
        Self
    }
}

#[derive(Debug, Deserialize)]
struct AlphaVisionInput {
    action: String,
    #[serde(default)]
    target: Option<String>,
    #[serde(default)]
    roi: Option<Rect>,
    #[serde(default)]
    desktop_action: Option<Value>,
    #[serde(default)]
    reference_frame_id: Option<u64>,
    #[serde(default)]
    expected_window_id: Option<u64>,
    #[serde(default)]
    expected_window_rect: Option<Rect>,
    #[serde(default)]
    destructive: Option<bool>,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    rect: Option<Rect>,
}

#[async_trait]
impl Tool for AlphaVisionTool {
    fn name(&self) -> &str {
        "alpha_vision"
    }

    fn description(&self) -> &str {
        "ALPHA VISION desktop computer-use tool: observe screen/windows, execute safety-gated desktop actions, annotate, pause, resume, or emergency stop."
    }

    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "action": {
                    "type": "string",
                    "enum": ["observe", "act", "get_windows", "session_status", "pause", "resume", "stop", "annotate"]
                },
                "target": { "type": "string" },
                "roi": { "type": "object" },
                "desktop_action": { "type": "object" },
                "reference_frame_id": { "type": "integer" },
                "expected_window_id": { "type": "integer" },
                "expected_window_rect": { "type": "object" },
                "destructive": { "type": "boolean" },
                "reason": { "type": "string" },
                "label": { "type": "string" },
                "rect": { "type": "object" }
            },
            "required": ["action"]
        })
    }

    async fn execute(&self, input: Value, ctx: ToolContext) -> Result<ToolOutput> {
        let parsed: AlphaVisionInput = serde_json::from_value(input)?;
        let rt = shared_runtime();
        let actor = ctx.session_id;

        match parsed.action.as_str() {
            "observe" => {
                let target = match parsed.target.as_deref().unwrap_or("primary_monitor") {
                    "virtual_desktop" => CaptureTarget::VirtualDesktop,
                    "active_window" => CaptureTarget::ActiveWindow,
                    _ => CaptureTarget::PrimaryMonitor,
                };
                let frame = rt.observe(&actor, target, parsed.roi)?;
                let meta = serde_json::to_value(&frame)?;
                Ok(ToolOutput::new(meta.to_string())
                    .with_title("alpha_vision observe")
                    .with_labeled_image(
                        frame.mime_type.clone(),
                        STANDARD.encode(&frame.image_bytes),
                        "desktop",
                    ))
            }
            "act" => {
                let action_val = parsed
                    .desktop_action
                    .ok_or_else(|| anyhow::anyhow!("missing `desktop_action`"))?;
                let action = parse_action_value(&action_val).map_err(|e| anyhow::anyhow!(e))?;
                let exec_ctx = ActionExecutionContext {
                    agent_id: actor,
                    reference_frame_id: parsed.reference_frame_id,
                    expected_window_id: parsed.expected_window_id,
                    expected_window_rect: parsed.expected_window_rect,
                    explicit_destructive: parsed.destructive.unwrap_or(false),
                };
                // Internal agent tool calls NEVER hold a PhysicalApprovalToken (`None`).
                let state = rt.act(action, exec_ctx, None)?;
                Ok(ToolOutput::new(json!({ "status": "ok", "state": state }).to_string()))
            }
            "get_windows" => {
                let monitors = rt.list_monitors().unwrap_or_default();
                let windows = rt.list_windows().unwrap_or_default();
                Ok(ToolOutput::new(
                    json!({ "monitors": monitors, "windows": windows }).to_string(),
                ))
            }
            "session_status" => Ok(ToolOutput::new(serde_json::to_string(&rt.status())?)),
            "pause" => {
                rt.pause(
                    &actor,
                    parsed.reason.as_deref().unwrap_or("paused by agent"),
                );
                Ok(ToolOutput::new(json!({ "state": "PAUSED" }).to_string()))
            }
            "resume" => {
                rt.resume(&actor)?;
                Ok(ToolOutput::new(json!({ "state": "IDLE" }).to_string()))
            }
            "stop" => {
                rt.emergency_stop(
                    &actor,
                    parsed.reason.as_deref().unwrap_or("stopped by agent"),
                );
                Ok(ToolOutput::new(json!({ "state": "STOPPED" }).to_string()))
            }
            "annotate" => {
                let label = parsed.label.unwrap_or_else(|| "annotation".to_string());
                let rect = parsed.rect.unwrap_or(Rect {
                    x: 0,
                    y: 0,
                    width: 100,
                    height: 40,
                });
                let ann = rt.annotate(label, rect, None, actor);
                Ok(ToolOutput::new(serde_json::to_string(&ann)?))
            }
            other => anyhow::bail!("unknown alpha_vision action `{other}`"),
        }
    }
}
