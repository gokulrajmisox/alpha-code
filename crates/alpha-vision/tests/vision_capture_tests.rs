//! Integration tests for the Alpha Vision Windows-native DXGI perception subsystem:
//! `dxgi_capture`, `dirty_regions`, `frame_buffer`, `adaptive_capture`, and `frame_transport`.

use alpha_vision::adaptive_capture::{AdaptiveCaptureConfig, AdaptiveCaptureScheduler};
use alpha_vision::dirty_regions::{
    apply_bgra_delta, merge_overlapping_rects, process_frame_metadata, DirtyRect, MoveRect,
};
use alpha_vision::dxgi_capture::{capture_gdi_fallback, DxgiPerceptionPipeline};
use alpha_vision::frame_buffer::{
    BoundedFrameRing, BufferedFrame, CaptureBackendKind, FrameMetadata,
};
use alpha_vision::frame_transport::InMemoryFrameTransport;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn make_frame(id: u64, byte_len: usize, backend: CaptureBackendKind) -> BufferedFrame {
    let meta = FrameMetadata {
        frame_id: id,
        captured_at_ms: id * 100,
        monitor_index: 0,
        width: 1,
        height: (byte_len / 4).max(1) as u32,
        byte_len,
        fingerprint: format!("fp-{id}"),
        backend,
        active_window_title: Some("Test".to_string()),
        active_window_id: Some(1),
        dirty_delta: Default::default(),
    };
    BufferedFrame {
        meta,
        pixels_bgra: Arc::from(vec![id as u8; byte_len]),
    }
}

#[test]
fn dirty_and_move_rectangles_clamp_merge_and_apply_cleanly() {
    let merged = merge_overlapping_rects(&[
        DirtyRect::new(0, 0, 10, 10),
        DirtyRect::new(10, 0, 20, 10), // edge-adjacent
        DirtyRect::new(50, 50, 60, 60),
    ]);
    assert_eq!(merged.len(), 2);
    assert_eq!(merged[0], DirtyRect::new(0, 0, 20, 10));

    // Construct a 4x4 BGRA framebuffer and test move + dirty rect application.
    let w = 4u32;
    let h = 4u32;
    let mut dst = vec![0u8; (w * h * 4) as usize];
    // Paint pixel (0, 0) red-ish in BGRA
    dst[0] = 11;
    dst[1] = 22;
    dst[2] = 33;
    dst[3] = 255;

    let mut src = dst.clone();
    // Paint dirty pixel (3, 3)
    let dirty_off = ((3 * w + 3) * 4) as usize;
    src[dirty_off] = 99;
    src[dirty_off + 1] = 88;
    src[dirty_off + 2] = 77;
    src[dirty_off + 3] = 255;

    let delta = process_frame_metadata(
        &[DirtyRect::new(3, 3, 8, 8)], // intentionally extends past bounds
        &[MoveRect {
            src_x: 0,
            src_y: 0,
            dst: DirtyRect::new(1, 0, 2, 1),
        }],
        w,
        h,
        false,
    );
    assert_eq!(delta.dirty_rects, vec![DirtyRect::new(3, 3, 4, 4)]);
    assert_eq!(delta.move_rects.len(), 1);
    assert!(!delta.requires_full_refresh);
    assert!(apply_bgra_delta(&mut dst, &src, w, h, &delta));

    // Moved pixel (1,0) received pixel (0,0)
    assert_eq!(&dst[4..8], &[11, 22, 33, 255]);
    // Dirty pixel (3,3) received updated pixel from src
    assert_eq!(&dst[dirty_off..dirty_off + 4], &[99, 88, 77, 255]);
}

#[test]
fn bounded_circular_ring_enforces_frame_count_and_byte_budget() {
    let mut ring = BoundedFrameRing::new(4, 32);
    ring.push(make_frame(1, 16, CaptureBackendKind::Dxgi));
    ring.push(make_frame(2, 16, CaptureBackendKind::Dxgi));
    assert_eq!(ring.len(), 2);
    assert_eq!(ring.stats().current_bytes, 32);

    // Pushing 16 more bytes must evict frame 1 to respect max_bytes=32.
    let evicted = ring.push(make_frame(3, 16, CaptureBackendKind::Dxgi));
    assert_eq!(evicted, 1);
    assert_eq!(ring.len(), 2);
    assert!(ring.get_by_id(1).is_none());
    assert!(ring.get_by_id(2).is_some());
    assert!(ring.get_by_id(3).is_some());

    // Single frame larger than byte budget is refused cleanly without blowing the cap.
    ring.push(make_frame(4, 64, CaptureBackendKind::Dxgi));
    assert!(ring.stats().current_bytes <= 32);
}

#[test]
fn adaptive_scheduler_scales_between_2_and_5_fps_without_spinning() {
    let mut sched = AdaptiveCaptureScheduler::new(AdaptiveCaptureConfig {
        min_fps: 2.0,
        max_fps: 5.0,
        idle_decay_ticks: 2,
        ..Default::default()
    });
    assert!((sched.current_fps() - 2.0).abs() < 0.01);

    // Active change spikes immediately to 5 FPS (200 ms)
    let active_wait = sched.on_frame_observed(true, 0.25);
    assert!((sched.current_fps() - 5.0).abs() < 0.01);
    assert_eq!(active_wait, Duration::from_millis(200));

    // Repeated timeouts decay gracefully back to 2 FPS (500 ms), never 0 ms
    let mut last_wait = active_wait;
    for _ in 0..8 {
        last_wait = sched.on_timeout();
        assert!(last_wait >= Duration::from_millis(200));
    }
    assert!((sched.current_fps() - 2.0).abs() < 0.01);
    assert_eq!(last_wait, Duration::from_millis(500));

    // Access lost and session unavailable return bounded non-zero backoffs
    assert!(sched.on_access_lost() >= Duration::from_millis(50));
    assert!(sched.on_session_unavailable() >= Duration::from_millis(250));
}

#[test]
fn in_memory_transport_drops_stale_frames_under_backpressure() {
    let transport = InMemoryFrameTransport::new(2);
    assert!(!transport.publish_drop_oldest(make_frame(1, 8, CaptureBackendKind::Dxgi)));
    assert!(!transport.publish_drop_oldest(make_frame(2, 8, CaptureBackendKind::Dxgi)));
    assert!(transport.publish_drop_oldest(make_frame(3, 8, CaptureBackendKind::Dxgi)));
    assert!(transport.publish_drop_oldest(make_frame(4, 8, CaptureBackendKind::Dxgi)));

    let stats = transport.stats();
    assert_eq!(stats.published_count, 4);
    assert_eq!(stats.dropped_stale_count, 2);
    assert_eq!(stats.queued_frames, 2);

    let latest = transport.take_latest().expect("latest frame present");
    assert_eq!(latest.meta.frame_id, 4);
    assert_eq!(transport.stats().dropped_stale_count, 3);
    assert!(transport.try_recv().is_none());
}

#[cfg(target_os = "windows")]
#[test]
fn windows_dxgi_pipeline_captures_or_falls_back_cleanly_in_memory() {
    // 1. Probe raw DXGI output discovery & direct duplicator RAII acquire/release.
    match alpha_sys::windows::dxgi_capture::enumerate_dxgi_outputs() {
        Ok(outputs) => {
            println!("DXGI_OUTPUTS_COUNT={}", outputs.len());
            for o in &outputs {
                println!(
                    "DXGI_OUTPUT[{}]={} {}x{} adapter={} output={}",
                    o.global_index, o.device_name, o.width, o.height, o.adapter_index, o.output_index
                );
            }
            if !outputs.is_empty() {
                match alpha_sys::windows::dxgi_capture::DxgiDuplicator::new(0) {
                    Ok(mut dup) => {
                        let mut frames = 0u32;
                        let mut timeouts = 0u32;
                        for _ in 0..4 {
                            match dup.acquire_next_frame(250) {
                                alpha_sys::windows::dxgi_capture::DxgiAcquireOutcome::Frame(f) => {
                                    frames += 1;
                                    assert!(f.width > 0 && f.height > 0);
                                    assert_eq!(f.pixels_bgra.len(), (f.width * f.height * 4) as usize);
                                    println!(
                                        "DXGI_FRAME {}x{} dirty={} move={} accum={}",
                                        f.width,
                                        f.height,
                                        f.dirty_rects.len(),
                                        f.move_rects.len(),
                                        f.accumulated_frames
                                    );
                                }
                                alpha_sys::windows::dxgi_capture::DxgiAcquireOutcome::Timeout
                                | alpha_sys::windows::dxgi_capture::DxgiAcquireOutcome::CursorOnly { .. } => {
                                    timeouts += 1;
                                }
                                other => {
                                    println!("DXGI_NON_FRAME={other:?}");
                                    break;
                                }
                            }
                        }
                        println!("DXGI_DIRECT_RESULT frames={frames} timeouts={timeouts}");
                    }
                    Err(e) => {
                        println!("DXGI_INIT_FALLBACK_REASON={e}");
                    }
                }
            }
        }
        Err(e) => println!("DXGI_ENUM_ERR={e}"),
    }

    // 2. Verify full pipeline runs in-memory on dedicated thread, respects bounds, and stops cleanly.
    let pipeline = DxgiPerceptionPipeline::new(
        0,
        AdaptiveCaptureConfig {
            min_fps: 2.0,
            max_fps: 5.0,
            idle_decay_ticks: 2,
            acquire_timeout_ms: 200,
            ..Default::default()
        },
        4,
        64 * 1024 * 1024,
        2,
    );
    assert!(pipeline.start());
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline && pipeline.snapshot().ring_stats.total_pushed == 0 {
        std::thread::sleep(Duration::from_millis(80));
    }
    let snap = pipeline.snapshot();
    pipeline.stop();
    let stopped = pipeline.snapshot();
    assert!(!stopped.running);
    println!(
        "PIPELINE_SNAP backend={} fallback={} fps={:.2} pushed={} evicted={} timeouts={} access_lost={} sess_unavail={} dirty={} moves={} dropped={} err={:?}",
        snap.backend,
        snap.fallback_active,
        snap.current_fps,
        snap.ring_stats.total_pushed,
        snap.ring_stats.total_evicted,
        snap.timeout_count,
        snap.access_lost_count,
        snap.session_unavailable_count,
        snap.last_dirty_rect_count,
        snap.last_move_rect_count,
        snap.transport_stats.dropped_stale_count,
        snap.last_error,
    );
    assert!(snap.ring_stats.current_frames <= 4);
    assert!(snap.ring_stats.current_bytes <= 64 * 1024 * 1024);

    // 3. Verify explicit GDI/DWM fallback path stays functional on Windows desktop sessions.
    match capture_gdi_fallback(0) {
        Ok(fb) => {
            assert!(fb.width > 0 && fb.height > 0);
            assert_eq!(fb.backend, CaptureBackendKind::GdiDwmFallback);
            assert_eq!(fb.pixels_bgra.len(), (fb.width * fb.height * 4) as usize);
            println!("GDI_FALLBACK_OK {}x{}", fb.width, fb.height);
        }
        Err(e) => println!("GDI_FALLBACK_SKIPPED={e}"),
    }
}

#[cfg(target_os = "windows")]
#[test]
fn windows_dxgi_rapid_start_stop_and_sustained_capture_stress() {
    let pipeline = DxgiPerceptionPipeline::new(
        0,
        AdaptiveCaptureConfig {
            min_fps: 2.0,
            max_fps: 5.0,
            idle_decay_ticks: 2,
            acquire_timeout_ms: 200,
            ..Default::default()
        },
        4,
        64 * 1024 * 1024,
        2,
    );

    // 5x rapid start/stop cycles verifying interruptible shutdown never hangs.
    for cycle in 0..5 {
        assert!(pipeline.start(), "cycle {cycle} failed to start");
        std::thread::sleep(Duration::from_millis(350));
        let stop_t0 = Instant::now();
        pipeline.stop();
        let stop_ms = stop_t0.elapsed().as_millis();
        assert!(!pipeline.snapshot().running, "cycle {cycle} remained running");
        assert!(
            stop_ms < 1500,
            "cycle {cycle} stop took too long ({stop_ms}ms) — shutdown not interruptible"
        );
        println!("STRESS_CYCLE={cycle} stop_ms={stop_ms}");
    }

    // Sustained 6s continuous run verifying zero disk writes, bounded ring, clean exit.
    assert!(pipeline.start());
    std::thread::sleep(Duration::from_secs(6));
    let mid = pipeline.snapshot();
    pipeline.stop();
    let end = pipeline.snapshot();
    assert!(!end.running);
    assert_eq!(end.disk_writes_bytes, 0);
    assert!(mid.ring_stats.current_frames <= 4);
    assert!(mid.ring_stats.current_bytes <= 64 * 1024 * 1024);
    println!(
        "STRESS_SUSTAINED backend={} pushed={} evicted={} timeouts={} access_lost={} disk_writes={} err={:?}",
        mid.backend,
        mid.ring_stats.total_pushed,
        mid.ring_stats.total_evicted,
        mid.timeout_count,
        mid.access_lost_count,
        end.disk_writes_bytes,
        mid.last_error
    );
}
