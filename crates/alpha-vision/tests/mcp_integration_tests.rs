use alpha_vision::AlphaVisionRuntime;
use alpha_vision::config::AlphaVisionConfig;
use alpha_vision::mcp_server::McpDesktopServer;
use alpha_vision::platform::mock::MockDesktopBackend;
use serde_json::{Value, json};
use std::sync::Arc;

#[test]
fn mcp_stdio_tools_lifecycle_and_safety_enforcement() {
    let mut cfg = AlphaVisionConfig::default();
    cfg.enabled = true;
    let rt = Arc::new(AlphaVisionRuntime::with_backend(
        cfg,
        Arc::new(MockDesktopBackend::new()),
    ));
    let server = McpDesktopServer::new(rt.clone());

    // 1. initialize
    let init: Value = serde_json::from_str(
        &server
            .handle_line(&json!({"jsonrpc":"2.0","id":1,"method":"initialize"}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(init["result"]["serverInfo"]["name"], "alpha-vision-mcp");

    // 2. tools/list has all 8 tools
    let list: Value = serde_json::from_str(
        &server
            .handle_line(&json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}).to_string())
            .unwrap(),
    )
    .unwrap();
    let names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    for required in [
        "desktop_observe",
        "desktop_act",
        "desktop_get_windows",
        "desktop_get_session_status",
        "desktop_pause",
        "desktop_resume",
        "desktop_stop",
        "desktop_annotate",
    ] {
        assert!(names.contains(&required), "missing tool {required}");
    }

    // 3. desktop_observe
    let obs: Value = serde_json::from_str(
        &server
            .handle_line(
                &json!({
                    "jsonrpc":"2.0","id":3,"method":"tools/call",
                    "params":{"name":"desktop_observe","arguments":{"target":"primary_monitor"}}
                })
                .to_string(),
            )
            .unwrap(),
    )
    .unwrap();
    assert_eq!(obs["result"]["isError"], false);
    assert_eq!(obs["result"]["content"][1]["type"], "image");

    // 4. desktop_annotate + desktop_get_windows + desktop_get_session_status
    let ann: Value = serde_json::from_str(
        &server
            .handle_line(
                &json!({
                    "jsonrpc":"2.0","id":4,"method":"tools/call",
                    "params":{"name":"desktop_annotate","arguments":{"label":"Submit button","x":100,"y":100,"width":80,"height":32}}
                })
                .to_string(),
            )
            .unwrap(),
    )
    .unwrap();
    assert_eq!(ann["result"]["isError"], false);

    // 5. Destructive action via MCP enters REVIEWING and cannot be bypassed via desktop_resume
    let act: Value = serde_json::from_str(
        &server
            .handle_line(
                &json!({
                    "jsonrpc":"2.0","id":5,"method":"tools/call",
                    "params":{"name":"desktop_act","arguments":{"destructive":true,"action":{"kind":"wait","ms":10}}}
                })
                .to_string(),
            )
            .unwrap(),
    )
    .unwrap();
    assert_eq!(act["result"]["isError"], true);

    let resume_blocked: Value = serde_json::from_str(
        &server
            .handle_line(
                &json!({
                    "jsonrpc":"2.0","id":6,"method":"tools/call",
                    "params":{"name":"desktop_resume","arguments":{}}
                })
                .to_string(),
            )
            .unwrap(),
    )
    .unwrap();
    assert_eq!(resume_blocked["result"]["isError"], true);

    // 6. desktop_stop
    let stop: Value = serde_json::from_str(
        &server
            .handle_line(
                &json!({
                    "jsonrpc":"2.0","id":7,"method":"tools/call",
                    "params":{"name":"desktop_stop","arguments":{"reason":"test halt"}}
                })
                .to_string(),
            )
            .unwrap(),
    )
    .unwrap();
    assert_eq!(stop["result"]["isError"], false);
}
