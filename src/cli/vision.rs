use alpha_vision::AlphaVisionRuntime;
use alpha_vision::bench::run_local_benchmark;
use alpha_vision::config::AlphaVisionConfig;
use alpha_vision::mcp_server::McpDesktopServer;
use alpha_vision::platform::{CaptureTarget, DesktopBackend, Rect, mock::MockDesktopBackend};
use alpha_vision::ui_server;
use anyhow::Result;
use clap::Subcommand;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Subcommand, Debug)]
pub(crate) enum VisionCommand {
    /// Show ALPHA VISION platform capabilities, safety state, and privacy disclosure
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Run the native ALPHA VISION stdio MCP server (for ~/.alpha/mcp.json)
    Mcp {
        /// Use deterministic in-memory mock desktop backend
        #[arg(long)]
        mock: bool,
    },
    /// Launch the ALPHA VISION Obsidian web console
    Ui {
        /// Address to bind the local HTTP console
        #[arg(long, default_value = "127.0.0.1:8791")]
        bind: String,
        /// Use deterministic in-memory mock desktop backend
        #[arg(long)]
        mock: bool,
    },
    /// Capture a single on-demand screenshot with privacy redaction
    Observe {
        /// Optional ROI as x,y,width,height
        #[arg(long)]
        roi: Option<String>,
        /// Optional output PNG file path
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Benchmark real local desktop capture, encoding, and safety gate latency
    Bench {
        #[arg(long, default_value_t = 5)]
        iterations: usize,
        #[arg(long)]
        json: bool,
    },
}

fn build_runtime(mock: bool) -> Arc<AlphaVisionRuntime> {
    let cfg = AlphaVisionConfig::from_vision_config(&crate::config::Config::load().vision);
    if mock {
        Arc::new(AlphaVisionRuntime::with_backend(
            cfg,
            Arc::new(MockDesktopBackend::new()) as Arc<dyn DesktopBackend>,
        ))
    } else {
        Arc::new(AlphaVisionRuntime::new_native(cfg))
    }
}

fn parse_roi(raw: &str) -> Result<Rect> {
    let parts: Vec<i32> = raw
        .split(',')
        .map(|s| s.trim().parse::<i32>())
        .collect::<std::result::Result<Vec<_>, _>>()?;
    anyhow::ensure!(parts.len() == 4, "ROI must be x,y,width,height");
    Ok(Rect {
        x: parts[0],
        y: parts[1],
        width: parts[2],
        height: parts[3],
    })
}

pub(crate) async fn run_vision_command(cmd: VisionCommand) -> Result<()> {
    match cmd {
        VisionCommand::Status { json } => {
            let rt = build_runtime(false);
            let status = rt.status();
            if json {
                println!("{}", serde_json::to_string_pretty(&status)?);
            } else {
                println!("ALPHA VISION Status");
                println!("  OS / Display:   {} ({})", status.capabilities.os, status.capabilities.display_server);
                println!("  Safety State:   {:?}", status.safety.state);
                println!("  Provider:       {} ({}, local_only={})", status.provider.provider.as_str(), status.provider.model, status.provider.local_only);
                println!("  HUD Exclusion:  {}", status.hud_exclusion_active);
                println!("  Voice Mode:     {} (mic_streaming={})", status.voice.mode.as_str(), status.voice.mic_streaming);
                if !status.capabilities.unsupported_reasons.is_empty() {
                    println!("  Unsupported:    {}", status.capabilities.unsupported_reasons.join("; "));
                }
            }
        }
        VisionCommand::Mcp { mock } => {
            let rt = build_runtime(mock);
            let server = McpDesktopServer::new(rt);
            server.serve_stdio()?;
        }
        VisionCommand::Ui { bind, mock } => {
            let rt = build_runtime(mock);
            eprintln!("ALPHA VISION console listening on http://{bind}");
            ui_server::serve_http(rt, &bind).await?;
        }
        VisionCommand::Observe { roi, out } => {
            let rt = build_runtime(false);
            let roi_rect = roi.as_deref().map(parse_roi).transpose()?;
            let frame = rt.observe("cli", CaptureTarget::PrimaryMonitor, roi_rect)?;
            if let Some(path) = out {
                std::fs::write(&path, &frame.image_bytes)?;
                println!("Captured frame {} ({}x{}, {} bytes) -> {}", frame.frame_id, frame.width, frame.height, frame.byte_len, path.display());
            } else {
                println!("{}", serde_json::to_string_pretty(&frame)?);
            }
        }
        VisionCommand::Bench { iterations, json } => {
            let rt = build_runtime(false);
            let report = run_local_benchmark(&rt, iterations)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!("ALPHA VISION Local Benchmark ({} iterations)", report.iterations);
                println!("  Platform:        {} ({})", report.os, report.display_server);
                println!("  Frame Size:      {}x{} ({} bytes avg)", report.frame_width, report.frame_height, report.encoded_bytes_avg);
                println!("  Full Capture:    avg {:.2} ms (min {:.2} ms, max {:.2} ms)", report.full_capture_avg_ms, report.full_capture_min_ms, report.full_capture_max_ms);
                println!("  ROI Capture:     avg {:.2} ms", report.roi_capture_avg_ms);
                println!("  Safety Gate:     avg {:.1} us", report.safety_gate_avg_us);
                println!("  Est Peak Buffer: {:.2} MB", (report.estimated_peak_buffer_bytes as f64) / (1024.0 * 1024.0));
            }
        }
    }
    Ok(())
}
