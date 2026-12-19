use crate::config::{CaptureConfig, ImageEncoding, PrivacyPolicy};
use crate::platform::{CaptureTarget, DesktopBackend, RawFrame, Rect, WindowInfo};
use anyhow::Result;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::{ColorType, ImageEncoder, RgbaImage, imageops::FilterType};
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CapturedFrame {
    pub frame_id: u64,
    pub captured_at_ms: u64,
    pub width: u32,
    pub height: u32,
    pub orig_width: u32,
    pub orig_height: u32,
    pub capture_rect: Rect,
    pub scale_x: f64,
    pub scale_y: f64,
    pub monitor_id: Option<String>,
    pub active_window: Option<WindowInfo>,
    pub hud_excluded: bool,
    pub redacted_regions: Vec<Rect>,
    pub mime_type: String,
    #[serde(skip_serializing)]
    pub image_bytes: Vec<u8>,
    pub byte_len: usize,
    pub sha_fingerprint: String,
}

/// Reusable scratch buffer pool so repeated on-demand captures avoid unnecessary heap churn.
#[derive(Default)]
pub struct FrameBufferPool {
    rgba_scratch: Mutex<Vec<u8>>,
    encoded_scratch: Mutex<Vec<u8>>,
}

impl FrameBufferPool {
    pub fn new() -> Self {
        Self::default()
    }
}

pub struct CaptureManager {
    pool: FrameBufferPool,
    next_frame_id: Mutex<u64>,
}

/// Tracks adaptive change-gated frame capture so idle desktops avoid redundant
/// preview redraws, IPC serialization, and vision model calls.
#[derive(Clone, Debug)]
pub struct ChangeGatedCaptureState {
    pub last_fingerprint: Option<String>,
    pub last_capture_ms: u64,
    pub min_interval_ms: u64,
    pub max_interval_ms: u64,
    pub skipped_unchanged_count: u64,
}

impl Default for ChangeGatedCaptureState {
    fn default() -> Self {
        Self::new(250, 5000)
    }
}

impl ChangeGatedCaptureState {
    pub fn new(min_interval_ms: u64, max_interval_ms: u64) -> Self {
        Self {
            last_fingerprint: None,
            last_capture_ms: 0,
            min_interval_ms: min_interval_ms.max(50),
            max_interval_ms: max_interval_ms.max(min_interval_ms.max(50)),
            skipped_unchanged_count: 0,
        }
    }

    pub fn should_capture(&self, now: u64) -> bool {
        if self.last_fingerprint.is_none() {
            return true;
        }
        now.saturating_sub(self.last_capture_ms) >= self.min_interval_ms
    }

    pub fn record_fingerprint(&mut self, fingerprint: &str, now: u64) -> bool {
        let changed = self.last_fingerprint.as_deref() != Some(fingerprint);
        self.last_capture_ms = now;
        if changed {
            self.last_fingerprint = Some(fingerprint.to_string());
        } else {
            self.skipped_unchanged_count += 1;
        }
        changed
    }
}

impl Default for CaptureManager {
    fn default() -> Self {
        Self::new()
    }
}

impl CaptureManager {
    pub fn new() -> Self {
        Self {
            pool: FrameBufferPool::new(),
            next_frame_id: Mutex::new(1),
        }
    }

    pub fn capture_on_demand(
        &self,
        backend: &dyn DesktopBackend,
        target: &CaptureTarget,
        roi: Option<Rect>,
        cfg: &CaptureConfig,
        privacy: &PrivacyPolicy,
    ) -> Result<CapturedFrame> {
        let raw = backend.capture_raw(target, roi, cfg.exclude_hud)?;
        let windows = backend.list_windows().unwrap_or_default();
        let active_window = backend.foreground_window();
        self.process_raw_frame(raw, &windows, active_window, cfg, privacy)
    }

    /// Capture a frame and report whether its content fingerprint changed since
    /// the previous observation tracked in `gate`.
    pub fn capture_if_changed(
        &self,
        backend: &dyn DesktopBackend,
        target: &CaptureTarget,
        roi: Option<Rect>,
        cfg: &CaptureConfig,
        privacy: &PrivacyPolicy,
        gate: &mut ChangeGatedCaptureState,
    ) -> Result<(CapturedFrame, bool)> {
        let frame = self.capture_on_demand(backend, target, roi, cfg, privacy)?;
        let changed = gate.record_fingerprint(&frame.sha_fingerprint, frame.captured_at_ms);
        Ok((frame, changed))
    }

    pub fn process_raw_frame(
        &self,
        raw: RawFrame,
        windows: &[WindowInfo],
        active_window: Option<WindowInfo>,
        cfg: &CaptureConfig,
        privacy: &PrivacyPolicy,
    ) -> Result<CapturedFrame> {
        let orig_w = raw.width.max(1);
        let orig_h = raw.height.max(1);

        let mut rgba_buf = self.pool.rgba_scratch.lock().unwrap();
        let needed = (orig_w as usize) * (orig_h as usize) * 4;
        rgba_buf.clear();
        rgba_buf.reserve(needed);
        for chunk in raw.pixels_bgra.chunks_exact(4) {
            rgba_buf.push(chunk[2]); // R
            rgba_buf.push(chunk[1]); // G
            rgba_buf.push(chunk[0]); // B
            rgba_buf.push(chunk[3]); // A
        }
        if rgba_buf.len() < needed {
            rgba_buf.resize(needed, 255);
        }

        // Mask sensitive/excluded windows BEFORE encoding or transmission.
        let mut redacted_regions = Vec::new();
        let scale_to_raw_x = (orig_w as f64) / (raw.rect.width.max(1) as f64);
        let scale_to_raw_y = (orig_h as f64) / (raw.rect.height.max(1) as f64);
        for win in windows {
            if !win.is_visible {
                continue;
            }
            if window_matches_privacy_exclusion(win, privacy) {
                if let Some(inter) = raw.rect.intersection(&win.rect) {
                    redacted_regions.push(inter);
                    let rx0 = (((inter.x - raw.rect.x) as f64) * scale_to_raw_x).floor().max(0.0) as u32;
                    let ry0 = (((inter.y - raw.rect.y) as f64) * scale_to_raw_y).floor().max(0.0) as u32;
                    let rx1 = ((((inter.x - raw.rect.x + inter.width) as f64) * scale_to_raw_x).ceil() as u32).min(orig_w);
                    let ry1 = ((((inter.y - raw.rect.y + inter.height) as f64) * scale_to_raw_y).ceil() as u32).min(orig_h);
                    for py in ry0..ry1 {
                        for px in rx0..rx1 {
                            let off = ((py * orig_w + px) as usize) * 4;
                            if off + 3 < rgba_buf.len() {
                                // Obsidian mask
                                rgba_buf[off] = 11;
                                rgba_buf[off + 1] = 13;
                                rgba_buf[off + 2] = 18;
                                rgba_buf[off + 3] = 255;
                            }
                        }
                    }
                }
            }
        }

        let mut img = RgbaImage::from_raw(orig_w, orig_h, rgba_buf.clone())
            .ok_or_else(|| anyhow::anyhow!("failed to construct RGBA frame buffer"))?;

        // Aspect-preserving resize when exceeding configured max bounds.
        if orig_w > cfg.max_width.max(1) || orig_h > cfg.max_height.max(1) {
            let ratio_w = (cfg.max_width.max(1) as f64) / (orig_w as f64);
            let ratio_h = (cfg.max_height.max(1) as f64) / (orig_h as f64);
            let ratio = ratio_w.min(ratio_h).min(1.0);
            let new_w = ((orig_w as f64) * ratio).round().max(1.0) as u32;
            let new_h = ((orig_h as f64) * ratio).round().max(1.0) as u32;
            img = image::imageops::resize(&img, new_w, new_h, FilterType::Triangle);
        }

        let out_w = img.width();
        let out_h = img.height();

        let mut encoded = self.pool.encoded_scratch.lock().unwrap();
        encoded.clear();
        let mime_type = match cfg.encoding {
            ImageEncoding::Png => {
                PngEncoder::new(&mut *encoded).write_image(
                    img.as_raw(),
                    out_w,
                    out_h,
                    ColorType::Rgba8.into(),
                )?;
                "image/png".to_string()
            }
            ImageEncoding::Jpeg => {
                let rgb = image::DynamicImage::ImageRgba8(img).to_rgb8();
                JpegEncoder::new_with_quality(&mut *encoded, cfg.jpeg_quality.clamp(30, 95))
                    .write_image(rgb.as_raw(), out_w, out_h, ColorType::Rgb8.into())?;
                "image/jpeg".to_string()
            }
        };

        let mut hasher = DefaultHasher::new();
        encoded.hash(&mut hasher);
        let sha_fingerprint = format!("{:016x}", hasher.finish());
        let image_bytes = encoded.clone();
        let byte_len = image_bytes.len();

        let mut id_guard = self.next_frame_id.lock().unwrap();
        let frame_id = *id_guard;
        *id_guard += 1;

        Ok(CapturedFrame {
            frame_id,
            captured_at_ms: now_ms(),
            width: out_w,
            height: out_h,
            orig_width: orig_w,
            orig_height: orig_h,
            capture_rect: raw.rect,
            scale_x: (out_w as f64) / (raw.rect.width.max(1) as f64),
            scale_y: (out_h as f64) / (raw.rect.height.max(1) as f64),
            monitor_id: raw.monitor_id,
            active_window,
            hud_excluded: raw.hud_excluded,
            redacted_regions,
            mime_type,
            image_bytes,
            byte_len,
            sha_fingerprint,
        })
    }
}

pub fn window_matches_privacy_exclusion(win: &WindowInfo, privacy: &PrivacyPolicy) -> bool {
    let title_lower = win.title.to_ascii_lowercase();
    privacy
        .excluded_apps
        .iter()
        .chain(privacy.excluded_title_patterns.iter())
        .any(|pat| {
            let p = pat.trim().to_ascii_lowercase();
            !p.is_empty() && title_lower.contains(&p)
        })
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn change_gate_tracks_unchanged_and_changed_fingerprints() {
        let mut gate = ChangeGatedCaptureState::new(200, 4000);
        assert!(gate.should_capture(100));
        assert!(gate.record_fingerprint("aaa", 100));
        assert!(!gate.should_capture(250));
        assert!(gate.should_capture(300));
        assert!(!gate.record_fingerprint("aaa", 350));
        assert_eq!(gate.skipped_unchanged_count, 1);
        assert!(gate.record_fingerprint("bbb", 600));
        assert_eq!(gate.last_fingerprint.as_deref(), Some("bbb"));
    }
}
