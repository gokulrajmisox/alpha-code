//! Safe cross-platform wrapper over native Windows DXGI Desktop Duplication
//! with automatic `DXGI_ERROR_ACCESS_LOST` recovery, monitor-change detection,
//! lock/session backoff, and seamless GDI/DWM fallback.
//!
//! Pure safe Rust (`#![forbid(unsafe_code)]`) — all COM `unsafe` stays inside `alpha-sys`.
//! Zero continuous disk writes.

use crate::adaptive_capture::{AdaptiveCaptureConfig, AdaptiveCaptureScheduler, ResourceProfile};
use crate::dirty_regions::{
    apply_bgra_delta, process_frame_metadata, DirtyRect, FrameDirtyDelta, MoveRect,
};
use crate::frame_buffer::{
    BoundedFrameRing, BufferedFrame, CaptureBackendKind, FrameMetadata, RingBufferStats,
};
use crate::frame_transport::{FrameTransportStats, InMemoryFrameTransport};
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CapturePipelineSnapshot {
    pub running: bool,
    pub backend: String,
    pub fallback_active: bool,
    pub current_fps: f32,
    pub monitor_index: u32,
    pub monitor_count: usize,
    pub recreate_count: u64,
    pub timeout_count: u64,
    pub access_lost_count: u64,
    pub session_unavailable_count: u64,
    pub last_dirty_rect_count: usize,
    pub last_move_rect_count: usize,
    pub last_coverage_ratio: f32,
    pub last_error: Option<String>,
    #[serde(default)]
    pub resource_profile: String,
    #[serde(default)]
    pub buffer_reuses: u64,
    #[serde(default)]
    pub frames_skipped_unchanged: u64,
    /// Always 0 on the memory-first DXGI capture path.
    #[serde(default)]
    pub disk_writes_bytes: u64,
    pub ring_stats: RingBufferStats,
    pub transport_stats: FrameTransportStats,
}

#[derive(Clone, Debug)]
pub struct RawDesktopCapture {
    pub width: u32,
    pub height: u32,
    pub dirty_delta: FrameDirtyDelta,
    pub backend: CaptureBackendKind,
    pub pixels_bgra: Vec<u8>,
}

fn sleep_interruptible(running: &AtomicBool, dur: Duration) {
    let step = Duration::from_millis(50);
    let mut remaining = dur;
    while !remaining.is_zero() && running.load(Ordering::Acquire) {
        let slice = remaining.min(step);
        thread::sleep(slice);
        remaining = remaining.saturating_sub(slice);
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn fingerprint_bgra(bytes: &[u8], width: u32, height: u32) -> String {
    // Fast deterministic sample hash (~256 samples + dimensions) avoiding heavy full-4K hashing.
    let mut h = DefaultHasher::new();
    width.hash(&mut h);
    height.hash(&mut h);
    bytes.len().hash(&mut h);
    if !bytes.is_empty() {
        let step = (bytes.len() / 512).max(1);
        let mut idx = 0;
        while idx < bytes.len() {
            bytes[idx].hash(&mut h);
            idx += step;
        }
        bytes[bytes.len() - 1].hash(&mut h);
    }
    format!("{:016x}", h.finish())
}

#[cfg(target_os = "windows")]
pub fn capture_gdi_fallback(monitor_index: u32) -> Result<RawDesktopCapture, String> {
    let monitors = alpha_sys::windows::desktop::enumerate_monitors()
        .map_err(|e| format!("GDI monitor enum failed: {e}"))?;
    let mon = monitors
        .get(monitor_index as usize)
        .or_else(|| monitors.iter().find(|m| m.is_primary))
        .or_else(|| monitors.first())
        .ok_or_else(|| "No monitors available for GDI fallback.".to_string())?;
    let cap = alpha_sys::windows::desktop::capture_region_bgra(mon.rect)
        .map_err(|e| format!("GDI fallback capture failed: {e}"))?;
    let w = cap.width.max(1);
    let h = cap.height.max(1);
    let delta = process_frame_metadata(&[], &[], w, h, true);
    Ok(RawDesktopCapture {
        width: w,
        height: h,
        dirty_delta: delta,
        backend: CaptureBackendKind::GdiDwmFallback,
        pixels_bgra: cap.pixels_bgra,
    })
}

#[cfg(not(target_os = "windows"))]
pub fn capture_gdi_fallback(_monitor_index: u32) -> Result<RawDesktopCapture, String> {
    Err("GDI/DWM fallback is only available on Windows.".to_string())
}

#[cfg(target_os = "windows")]
pub fn list_dxgi_output_count() -> usize {
    alpha_sys::windows::dxgi_capture::enumerate_dxgi_outputs()
        .map(|v| v.len())
        .unwrap_or(0)
}

#[cfg(not(target_os = "windows"))]
pub fn list_dxgi_output_count() -> usize {
    0
}

#[derive(Default)]
struct MutablePipelineMetrics {
    backend: String,
    fallback_active: bool,
    current_fps: f32,
    monitor_count: usize,
    last_dirty_rect_count: usize,
    last_move_rect_count: usize,
    last_coverage_ratio: f32,
    last_error: Option<String>,
}

/// Complete independent Windows-native perception pipeline:
/// `DXGI Desktop Duplication -> dirty/move regions -> adaptive 2-5 FPS -> bounded ring -> in-memory transport`.
pub struct DxgiPerceptionPipeline {
    monitor_index: u32,
    config: AdaptiveCaptureConfig,
    ring: Arc<Mutex<BoundedFrameRing>>,
    transport: InMemoryFrameTransport,
    running: Arc<AtomicBool>,
    profile_code: Arc<AtomicU8>,
    next_frame_id: Arc<AtomicU64>,
    recreate_count: Arc<AtomicU64>,
    timeout_count: Arc<AtomicU64>,
    access_lost_count: Arc<AtomicU64>,
    session_unavailable_count: Arc<AtomicU64>,
    buffer_reuses: Arc<AtomicU64>,
    frames_skipped_unchanged: Arc<AtomicU64>,
    metrics: Arc<Mutex<MutablePipelineMetrics>>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Default for DxgiPerceptionPipeline {
    fn default() -> Self {
        Self::new(0, AdaptiveCaptureConfig::default(), 8, 128 * 1024 * 1024, 4)
    }
}

impl DxgiPerceptionPipeline {
    pub fn new(
        monitor_index: u32,
        config: AdaptiveCaptureConfig,
        ring_capacity: usize,
        ring_max_bytes: usize,
        transport_capacity: usize,
    ) -> Self {
        Self {
            monitor_index,
            config,
            ring: Arc::new(Mutex::new(BoundedFrameRing::new(ring_capacity, ring_max_bytes))),
            transport: InMemoryFrameTransport::new(transport_capacity),
            running: Arc::new(AtomicBool::new(false)),
            profile_code: Arc::new(AtomicU8::new(ResourceProfile::Balanced.to_u8())),
            next_frame_id: Arc::new(AtomicU64::new(1)),
            recreate_count: Arc::new(AtomicU64::new(0)),
            timeout_count: Arc::new(AtomicU64::new(0)),
            access_lost_count: Arc::new(AtomicU64::new(0)),
            session_unavailable_count: Arc::new(AtomicU64::new(0)),
            buffer_reuses: Arc::new(AtomicU64::new(0)),
            frames_skipped_unchanged: Arc::new(AtomicU64::new(0)),
            metrics: Arc::new(Mutex::new(MutablePipelineMetrics {
                backend: "idle".to_string(),
                current_fps: 1.0,
                ..Default::default()
            })),
            worker: Mutex::new(None),
        }
    }

    pub fn transport(&self) -> InMemoryFrameTransport {
        self.transport.clone()
    }

    pub fn set_resource_profile(&self, profile: ResourceProfile) {
        self.profile_code.store(profile.to_u8(), Ordering::Release);
    }

    pub fn resource_profile(&self) -> ResourceProfile {
        ResourceProfile::from_u8(self.profile_code.load(Ordering::Acquire))
    }

    pub fn latest_frame(&self) -> Option<BufferedFrame> {
        self.ring.lock().ok()?.latest().cloned()
    }

    pub fn metadata_history(&self) -> Vec<FrameMetadata> {
        self.ring
            .lock()
            .map(|r| r.metadata_history())
            .unwrap_or_default()
    }

    pub fn snapshot(&self) -> CapturePipelineSnapshot {
        let m = self
            .metrics
            .lock()
            .map(|g| {
                (
                    g.backend.clone(),
                    g.fallback_active,
                    g.current_fps,
                    g.monitor_count,
                    g.last_dirty_rect_count,
                    g.last_move_rect_count,
                    g.last_coverage_ratio,
                    g.last_error.clone(),
                )
            })
            .unwrap_or_default();
        CapturePipelineSnapshot {
            running: self.running.load(Ordering::Acquire),
            backend: m.0,
            fallback_active: m.1,
            current_fps: m.2,
            monitor_index: self.monitor_index,
            monitor_count: m.3,
            recreate_count: self.recreate_count.load(Ordering::Relaxed),
            timeout_count: self.timeout_count.load(Ordering::Relaxed),
            access_lost_count: self.access_lost_count.load(Ordering::Relaxed),
            session_unavailable_count: self.session_unavailable_count.load(Ordering::Relaxed),
            last_dirty_rect_count: m.4,
            last_move_rect_count: m.5,
            last_coverage_ratio: m.6,
            last_error: m.7,
            resource_profile: self.resource_profile().as_str().to_string(),
            buffer_reuses: self.buffer_reuses.load(Ordering::Relaxed),
            frames_skipped_unchanged: self.frames_skipped_unchanged.load(Ordering::Relaxed),
            disk_writes_bytes: 0,
            ring_stats: self
                .ring
                .lock()
                .map(|r| r.stats())
                .unwrap_or_default(),
            transport_stats: self.transport.stats(),
        }
    }

    /// Push a captured frame into the bounded ring AND non-blocking in-memory transport.
    fn publish_frame(
        ring: &Mutex<BoundedFrameRing>,
        transport: &InMemoryFrameTransport,
        next_frame_id: &AtomicU64,
        monitor_index: u32,
        raw: RawDesktopCapture,
        prev_bgra: &mut Vec<u8>,
        prev_dims: &mut (u32, u32),
        last_fp: &mut Option<String>,
        active_window: Option<(u64, String)>,
    ) -> (FrameMetadata, bool) {
        let same_dims = *prev_dims == (raw.width, raw.height)
            && prev_bgra.len() == raw.pixels_bgra.len();
        let bytes_to_store = if same_dims && !raw.dirty_delta.requires_full_refresh && !raw.dirty_delta.dirty_rects.is_empty() {
            let mut next = prev_bgra.clone();
            if apply_bgra_delta(
                &mut next,
                &raw.pixels_bgra,
                raw.width,
                raw.height,
                &raw.dirty_delta,
            ) {
                next
            } else {
                raw.pixels_bgra
            }
        } else {
            raw.pixels_bgra
        };

        let fp = fingerprint_bgra(&bytes_to_store, raw.width, raw.height);
        let changed = last_fp.as_deref() != Some(fp.as_str())
            || !raw.dirty_delta.dirty_rects.is_empty()
            || !raw.dirty_delta.move_rects.is_empty();
        *prev_bgra = bytes_to_store.clone();
        *prev_dims = (raw.width, raw.height);
        if changed {
            *last_fp = Some(fp.clone());
        }

        let frame_id = next_frame_id.fetch_add(1, Ordering::Relaxed);
        let meta = FrameMetadata {
            frame_id,
            captured_at_ms: now_ms(),
            monitor_index,
            width: raw.width,
            height: raw.height,
            byte_len: bytes_to_store.len(),
            fingerprint: fp,
            backend: raw.backend,
            active_window_id: active_window.as_ref().map(|(id, _)| *id),
            active_window_title: active_window.map(|(_, t)| t),
            dirty_delta: raw.dirty_delta,
        };
        let buffered = BufferedFrame {
            meta: meta.clone(),
            pixels_bgra: Arc::from(bytes_to_store),
        };
        if let Ok(mut g) = ring.lock() {
            g.push(buffered.clone());
        }
        // Non-blocking publish drops stale frames under inference backpressure.
        transport.publish_drop_oldest(buffered);
        (meta, changed)
    }

    /// Start the dedicated OS capture thread (COM thread-safe; never blocks caller or inference).
    pub fn start(&self) -> bool {
        if self
            .running
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return false;
        }

        let running = Arc::clone(&self.running);
        let ring = Arc::clone(&self.ring);
        let transport = self.transport.clone();
        let next_frame_id = Arc::clone(&self.next_frame_id);
        let recreate_count = Arc::clone(&self.recreate_count);
        let timeout_count = Arc::clone(&self.timeout_count);
        let access_lost_count = Arc::clone(&self.access_lost_count);
        let session_unavailable_count = Arc::clone(&self.session_unavailable_count);
        let buffer_reuses = Arc::clone(&self.buffer_reuses);
        let frames_skipped_unchanged = Arc::clone(&self.frames_skipped_unchanged);
        let profile_code = Arc::clone(&self.profile_code);
        let metrics = Arc::clone(&self.metrics);
        let cfg = self.config.clone();
        let monitor_index = self.monitor_index;

        let handle = thread::Builder::new()
            .name("alpha-vision-dxgi".to_string())
            .spawn(move || {
                let mut active_profile = ResourceProfile::from_u8(profile_code.load(Ordering::Acquire));
                let mut scheduler = AdaptiveCaptureScheduler::new(cfg);
                scheduler.apply_profile(active_profile);
                let mut prev_bgra: Vec<u8> = Vec::new();
                let mut scratch_bgra: Vec<u8> = Vec::new();
                let mut prev_dims: (u32, u32) = (0, 0);
                let mut last_fp: Option<String> = None;

                #[cfg(target_os = "windows")]
                {
                    use alpha_sys::windows::dxgi_capture::{
                        DxgiAcquireOutcome, DxgiDuplicator,
                    };

                    let mut dup: Option<DxgiDuplicator> = None;
                    let mut last_mon_count = list_dxgi_output_count();
                    let mut last_mon_check = std::time::Instant::now();
                    let mut consecutive_init_failures: u32 = 0;

                    while running.load(Ordering::Acquire) {
                        let tick_res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        let desired_profile = ResourceProfile::from_u8(profile_code.load(Ordering::Acquire));
                        if desired_profile != active_profile {
                            active_profile = desired_profile;
                            scheduler.apply_profile(active_profile);
                        }
                        // Throttle DXGI factory creation/enumeration to avoid hybrid GPU driver churn.
                        let cur_mon_count = if last_mon_check.elapsed() >= Duration::from_secs(2) {
                            last_mon_check = std::time::Instant::now();
                            let c = list_dxgi_output_count();
                            if c != last_mon_count {
                                last_mon_count = c;
                                dup = None; // Topology changed -> recreate cleanly
                                prev_dims = (0, 0);
                                last_fp = None;
                            }
                            c
                        } else {
                            last_mon_count
                        };

                        if dup.is_none() {
                            match DxgiDuplicator::new(monitor_index) {
                                Ok(created) => {
                                    consecutive_init_failures = 0;
                                    recreate_count.fetch_add(1, Ordering::Relaxed);
                                    if let Ok(mut m) = metrics.lock() {
                                        m.backend = "dxgi".to_string();
                                        m.fallback_active = false;
                                        m.monitor_count = cur_mon_count;
                                        m.last_error = None;
                                    }
                                    dup = Some(created);
                                }
                                Err(err) => {
                                    consecutive_init_failures = consecutive_init_failures.saturating_add(1);
                                    let is_session = matches!(
                                        err,
                                        alpha_sys::windows::dxgi_capture::DxgiInitError::AccessDenied(_)
                                            | alpha_sys::windows::dxgi_capture::DxgiInitError::SessionDisconnected(_)
                                    );
                                    if is_session {
                                        session_unavailable_count.fetch_add(1, Ordering::Relaxed);
                                    }
                                    if let Ok(mut m) = metrics.lock() {
                                        m.backend = if is_session {
                                            "session_unavailable".to_string()
                                        } else {
                                            "gdi_dwm_fallback".to_string()
                                        };
                                        m.fallback_active = true;
                                        m.monitor_count = cur_mon_count;
                                        m.last_error = Some(err.to_string());
                                    }
                                    if !is_session {
                                        if let Ok(fb) = capture_gdi_fallback(monitor_index) {
                                            let fg = alpha_sys::windows::desktop::foreground_window()
                                                .map(|w| (w.id, w.title));
                                            let (meta, changed) = Self::publish_frame(
                                                &ring,
                                                &transport,
                                                &next_frame_id,
                                                monitor_index,
                                                fb,
                                                &mut prev_bgra,
                                                &mut prev_dims,
                                                &mut last_fp,
                                                fg,
                                            );
                                            let wait = scheduler.on_frame_observed(changed, meta.dirty_delta.coverage_ratio);
                                            if let Ok(mut m) = metrics.lock() {
                                                m.current_fps = scheduler.current_fps();
                                                m.last_dirty_rect_count = meta.dirty_delta.dirty_rects.len();
                                                m.last_move_rect_count = meta.dirty_delta.move_rects.len();
                                                m.last_coverage_ratio = meta.dirty_delta.coverage_ratio;
                                            }
                                            // Back off DXGI re-init attempts after repeated failures instead of thrashing GPU driver.
                                            let backoff = if consecutive_init_failures >= 5 {
                                                wait.max(Duration::from_secs(2))
                                            } else {
                                                wait
                                            };
                                            sleep_interruptible(&running, backoff);
                                            return;
                                        }
                                    }
                                    let backoff = scheduler
                                        .on_session_unavailable()
                                        .max(Duration::from_millis((500u64 * consecutive_init_failures.min(10) as u64).max(500)));
                                    sleep_interruptible(&running, backoff);
                                    return;
                                }
                            }
                        }

                        let reused_cap = scratch_bgra.capacity() > 0;
                        let Some(active_dup) = dup.as_mut() else {
                            sleep_interruptible(&running, Duration::from_millis(100));
                            return;
                        };
                        let outcome = active_dup
                            .acquire_next_frame_into(scheduler.acquire_timeout_ms(), &mut scratch_bgra);

                        match outcome {
                            DxgiAcquireOutcome::Frame(frame) => {
                                if reused_cap {
                                    buffer_reuses.fetch_add(1, Ordering::Relaxed);
                                }
                                let raw_dirty: Vec<DirtyRect> = frame
                                    .dirty_rects
                                    .into_iter()
                                    .map(|r| DirtyRect::new(r.left, r.top, r.right, r.bottom))
                                    .collect();
                                let raw_moves: Vec<MoveRect> = frame
                                    .move_rects
                                    .into_iter()
                                    .map(|mv| MoveRect {
                                        src_x: mv.src_x,
                                        src_y: mv.src_y,
                                        dst: DirtyRect::new(
                                            mv.dst.left,
                                            mv.dst.top,
                                            mv.dst.right,
                                            mv.dst.bottom,
                                        ),
                                    })
                                    .collect();
                                let force_full = prev_dims != (frame.width, frame.height);
                                let delta = process_frame_metadata(
                                    &raw_dirty,
                                    &raw_moves,
                                    frame.width,
                                    frame.height,
                                    force_full,
                                );
                                // Skip cloning/publishing unchanged frames so static desktops stay near-zero CPU/RAM churn.
                                if !force_full && delta.dirty_rects.is_empty() && delta.move_rects.is_empty() {
                                    frames_skipped_unchanged.fetch_add(1, Ordering::Relaxed);
                                    scratch_bgra = frame.pixels_bgra;
                                    let wait = scheduler.on_timeout();
                                    if let Ok(mut m) = metrics.lock() {
                                        m.current_fps = scheduler.current_fps();
                                    }
                                    sleep_interruptible(&running, wait);
                                    return;
                                }
                                let fg = alpha_sys::windows::desktop::foreground_window()
                                    .map(|w| (w.id, w.title));
                                let (meta, changed) = Self::publish_frame(
                                    &ring,
                                    &transport,
                                    &next_frame_id,
                                    monitor_index,
                                    RawDesktopCapture {
                                        width: frame.width,
                                        height: frame.height,
                                        dirty_delta: delta,
                                        backend: CaptureBackendKind::Dxgi,
                                        pixels_bgra: frame.pixels_bgra,
                                    },
                                    &mut prev_bgra,
                                    &mut prev_dims,
                                    &mut last_fp,
                                    fg,
                                );
                                if !changed {
                                    frames_skipped_unchanged.fetch_add(1, Ordering::Relaxed);
                                }
                                // Keep buffer warm for next tick without reallocating 8.3 MB per frame.
                                if scratch_bgra.capacity() == 0 && !prev_bgra.is_empty() {
                                    scratch_bgra = prev_bgra.clone();
                                }
                                let wait = scheduler.on_frame_observed(changed, meta.dirty_delta.coverage_ratio);
                                if let Ok(mut m) = metrics.lock() {
                                    m.backend = "dxgi".to_string();
                                    m.fallback_active = false;
                                    m.current_fps = scheduler.current_fps();
                                    m.monitor_count = cur_mon_count;
                                    m.last_dirty_rect_count = meta.dirty_delta.dirty_rects.len();
                                    m.last_move_rect_count = meta.dirty_delta.move_rects.len();
                                    m.last_coverage_ratio = meta.dirty_delta.coverage_ratio;
                                    m.last_error = None;
                                }
                                sleep_interruptible(&running, wait);
                            }
                            DxgiAcquireOutcome::Timeout | DxgiAcquireOutcome::CursorOnly { .. } => {
                                timeout_count.fetch_add(1, Ordering::Relaxed);
                                let wait = scheduler.on_timeout();
                                if let Ok(mut m) = metrics.lock() {
                                    m.current_fps = scheduler.current_fps();
                                }
                                sleep_interruptible(&running, wait);
                            }
                            DxgiAcquireOutcome::AccessLost(msg) => {
                                access_lost_count.fetch_add(1, Ordering::Relaxed);
                                dup = None;
                                prev_dims = (0, 0);
                                last_fp = None;
                                last_mon_check = std::time::Instant::now() - Duration::from_secs(10);
                                if let Ok(mut m) = metrics.lock() {
                                    m.last_error = Some(msg);
                                }
                                sleep_interruptible(&running, scheduler.on_access_lost());
                            }
                            DxgiAcquireOutcome::SessionUnavailable(msg) => {
                                session_unavailable_count.fetch_add(1, Ordering::Relaxed);
                                dup = None;
                                if let Ok(mut m) = metrics.lock() {
                                    m.backend = "session_unavailable".to_string();
                                    m.fallback_active = true;
                                    m.last_error = Some(msg);
                                }
                                sleep_interruptible(&running, scheduler.on_session_unavailable());
                            }
                            DxgiAcquireOutcome::FallbackRecommended(msg) => {
                                dup = None;
                                if let Ok(mut m) = metrics.lock() {
                                    m.backend = "gdi_dwm_fallback".to_string();
                                    m.fallback_active = true;
                                    m.last_error = Some(msg);
                                }
                                if let Ok(fb) = capture_gdi_fallback(monitor_index) {
                                    let fg = alpha_sys::windows::desktop::foreground_window()
                                        .map(|w| (w.id, w.title));
                                    let (meta, changed) = Self::publish_frame(
                                        &ring,
                                        &transport,
                                        &next_frame_id,
                                        monitor_index,
                                        fb,
                                        &mut prev_bgra,
                                        &mut prev_dims,
                                        &mut last_fp,
                                        fg,
                                    );
                                    sleep_interruptible(&running, scheduler.on_frame_observed(changed, meta.dirty_delta.coverage_ratio));
                                } else {
                                    sleep_interruptible(&running, Duration::from_millis(500));
                                }
                            }
                        }
                        }));
                        if tick_res.is_err() {
                            drop(dup);
                            if let Ok(mut m) = metrics.lock() {
                                m.backend = "error".to_string();
                                m.last_error = Some("Capture worker recovered from unexpected fault and stopped safely.".to_string());
                            }
                            running.store(false, Ordering::Release);
                            break;
                        }
                    }
                }

                #[cfg(not(target_os = "windows"))]
                {
                    let _ = (
                        &mut scheduler,
                        &mut prev_bgra,
                        &mut prev_dims,
                        &mut last_fp,
                        &ring,
                        &transport,
                        &next_frame_id,
                        &recreate_count,
                        &timeout_count,
                        &access_lost_count,
                        &session_unavailable_count,
                        monitor_index,
                    );
                    if let Ok(mut m) = metrics.lock() {
                        m.backend = "unsupported".to_string();
                        m.last_error = Some("DXGI Desktop Duplication requires Windows.".to_string());
                    }
                    running.store(false, Ordering::Release);
                }
            })
            .ok();

        if let Some(h) = handle {
            if let Ok(mut g) = self.worker.lock() {
                *g = Some(h);
            }
            true
        } else {
            self.running.store(false, Ordering::Release);
            false
        }
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::Release);
        if let Ok(mut g) = self.worker.lock() {
            if let Some(h) = g.take() {
                let _ = h.join();
            }
        }
    }
}

impl Drop for DxgiPerceptionPipeline {
    fn drop(&mut self) {
        self.stop();
    }
}
