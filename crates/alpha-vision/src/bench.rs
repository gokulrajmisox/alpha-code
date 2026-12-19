use crate::AlphaVisionRuntime;
use crate::platform::{CaptureTarget, DesktopAction, MouseButton, Rect};
use crate::safety::ActionExecutionContext;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::time::Instant;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VisionBenchmarkReport {
    pub iterations: usize,
    pub os: String,
    pub display_server: String,
    pub frame_width: u32,
    pub frame_height: u32,
    pub encoded_bytes_avg: usize,
    pub full_capture_avg_ms: f64,
    pub full_capture_min_ms: f64,
    pub full_capture_max_ms: f64,
    pub roi_capture_avg_ms: f64,
    pub safety_gate_avg_us: f64,
    pub estimated_peak_buffer_bytes: usize,
}

pub fn run_local_benchmark(
    runtime: &AlphaVisionRuntime,
    iterations: usize,
) -> Result<VisionBenchmarkReport> {
    let iters = iterations.max(1);
    let caps = runtime.capabilities();
    let mut full_times_ms = Vec::with_capacity(iters);
    let mut roi_times_ms = Vec::with_capacity(iters);
    let mut safety_times_us = Vec::with_capacity(iters);
    let mut total_bytes = 0usize;
    let mut frame_w = 0u32;
    let mut frame_h = 0u32;
    let mut orig_w = 0u32;
    let mut orig_h = 0u32;

    for _ in 0..iters {
        let t0 = Instant::now();
        let frame = runtime.observe("bench_runner", CaptureTarget::PrimaryMonitor, None)?;
        full_times_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
        frame_w = frame.width;
        frame_h = frame.height;
        orig_w = frame.orig_width;
        orig_h = frame.orig_height;
        total_bytes += frame.byte_len;

        let roi = Rect {
            x: frame.capture_rect.x,
            y: frame.capture_rect.y,
            width: (frame.capture_rect.width / 3).max(64),
            height: (frame.capture_rect.height / 3).max(64),
        };
        let t1 = Instant::now();
        let _ = runtime.observe("bench_runner", CaptureTarget::PrimaryMonitor, Some(roi))?;
        roi_times_ms.push(t1.elapsed().as_secs_f64() * 1000.0);

        let t2 = Instant::now();
        // Benchmark safety validation path without mutating desktop coordinates (Wait 0ms)
        let _ = runtime.act(
            DesktopAction::Wait { ms: 0 },
            ActionExecutionContext {
                agent_id: "bench_runner".to_string(),
                reference_frame_id: Some(frame.frame_id),
                expected_window_id: None,
                expected_window_rect: None,
                explicit_destructive: false,
            },
            None,
        );
        safety_times_us.push(t2.elapsed().as_secs_f64() * 1_000_000.0);
    }

    // Also include non-executing coordinate-check reference
    let _ = MouseButton::Left;

    let avg = |v: &[f64]| v.iter().sum::<f64>() / (v.len().max(1) as f64);
    let min = |v: &[f64]| v.iter().copied().fold(f64::INFINITY, f64::min);
    let max = |v: &[f64]| v.iter().copied().fold(0.0, f64::max);

    let raw_rgba_bytes = (orig_w as usize) * (orig_h as usize) * 4;
    let avg_encoded = total_bytes / iters;

    Ok(VisionBenchmarkReport {
        iterations: iters,
        os: caps.os,
        display_server: caps.display_server,
        frame_width: frame_w,
        frame_height: frame_h,
        encoded_bytes_avg: avg_encoded,
        full_capture_avg_ms: avg(&full_times_ms),
        full_capture_min_ms: min(&full_times_ms),
        full_capture_max_ms: max(&full_times_ms),
        roi_capture_avg_ms: avg(&roi_times_ms),
        safety_gate_avg_us: avg(&safety_times_us),
        estimated_peak_buffer_bytes: raw_rgba_bytes + avg_encoded,
    })
}
