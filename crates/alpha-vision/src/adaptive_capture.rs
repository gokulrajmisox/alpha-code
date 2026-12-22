//! Adaptive 2–5 FPS capture scheduler with non-spinning timeout & session backoff.
//!
//! Pure safe Rust (`#![forbid(unsafe_code)]`).
//! - Steps up immediately to `max_fps` (5 FPS / 200 ms) on dirty rects or window changes.
//! - Steps down gradually toward `min_fps` (2 FPS / 500 ms) when desktop is static or timing out.
//! - Applies bounded backoff on `ACCESS_LOST` / locked session without busy spinning.

use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ResourceProfile {
    LowResource,
    #[default]
    Balanced,
    HighPerformance,
}

impl ResourceProfile {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LowResource => "low_resource",
            Self::Balanced => "balanced",
            Self::HighPerformance => "high_performance",
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::LowResource,
            2 => Self::HighPerformance,
            _ => Self::Balanced,
        }
    }

    pub fn to_u8(self) -> u8 {
        match self {
            Self::LowResource => 0,
            Self::Balanced => 1,
            Self::HighPerformance => 2,
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "low" | "low_resource" | "eco" | "battery" => Self::LowResource,
            "high" | "high_performance" | "performance" | "turbo" => Self::HighPerformance,
            _ => Self::Balanced,
        }
    }

    pub fn to_config(self) -> AdaptiveCaptureConfig {
        match self {
            Self::LowResource => AdaptiveCaptureConfig {
                min_fps: 0.5,
                max_fps: 1.5,
                idle_decay_ticks: 2,
                session_backoff_ms: 2000,
                recreate_backoff_ms: 300,
                acquire_timeout_ms: 1000,
            },
            Self::Balanced => AdaptiveCaptureConfig {
                min_fps: 1.0,
                max_fps: 3.0,
                idle_decay_ticks: 3,
                session_backoff_ms: 1200,
                recreate_backoff_ms: 150,
                acquire_timeout_ms: 500,
            },
            Self::HighPerformance => AdaptiveCaptureConfig {
                min_fps: 2.0,
                max_fps: 5.0,
                idle_decay_ticks: 4,
                session_backoff_ms: 1000,
                recreate_backoff_ms: 120,
                acquire_timeout_ms: 250,
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AdaptiveCaptureConfig {
    pub min_fps: f32,
    pub max_fps: f32,
    /// Consecutive static/timeout ticks before slowing toward `min_fps`.
    pub idle_decay_ticks: u32,
    /// Backoff when DXGI session is locked / disconnected (`DXGI_ERROR_ACCESS_DENIED` / `SESSION_DISCONNECTED`).
    pub session_backoff_ms: u64,
    /// Backoff when recreating duplication after `DXGI_ERROR_ACCESS_LOST`.
    pub recreate_backoff_ms: u64,
    /// Timeout passed to `IDXGIOutputDuplication::AcquireNextFrame`.
    pub acquire_timeout_ms: u32,
}

impl Default for AdaptiveCaptureConfig {
    fn default() -> Self {
        ResourceProfile::Balanced.to_config()
    }
}

#[derive(Clone, Debug)]
pub struct AdaptiveCaptureScheduler {
    cfg: AdaptiveCaptureConfig,
    current_fps: f32,
    static_streak: u32,
    last_coverage_ratio: f32,
}

impl Default for AdaptiveCaptureScheduler {
    fn default() -> Self {
        Self::new(AdaptiveCaptureConfig::default())
    }
}

impl AdaptiveCaptureScheduler {
    pub fn new(mut cfg: AdaptiveCaptureConfig) -> Self {
        cfg.min_fps = cfg.min_fps.clamp(0.5, 5.0);
        cfg.max_fps = cfg.max_fps.clamp(cfg.min_fps, 30.0);
        let initial = cfg.min_fps;
        Self {
            cfg,
            current_fps: initial,
            static_streak: 0,
            last_coverage_ratio: 0.0,
        }
    }

    pub fn config(&self) -> &AdaptiveCaptureConfig {
        &self.cfg
    }

    pub fn apply_profile(&mut self, profile: ResourceProfile) {
        let mut cfg = profile.to_config();
        cfg.min_fps = cfg.min_fps.clamp(0.5, 5.0);
        cfg.max_fps = cfg.max_fps.clamp(cfg.min_fps, 30.0);
        self.cfg = cfg;
        self.current_fps = self.current_fps.clamp(self.cfg.min_fps, self.cfg.max_fps);
    }

    pub fn current_fps(&self) -> f32 {
        self.current_fps
    }

    pub fn static_streak(&self) -> u32 {
        self.static_streak
    }

    /// Record a captured frame outcome and return the next sleep interval (never zero).
    pub fn on_frame_observed(&mut self, changed: bool, coverage_ratio: f32) -> Duration {
        self.last_coverage_ratio = coverage_ratio.clamp(0.0, 1.0);
        if changed {
            self.static_streak = 0;
            // Scale smoothly between 3.5 FPS (small localized change) and max_fps (5 FPS on large activity).
            let target = if coverage_ratio >= 0.08 {
                self.cfg.max_fps
            } else {
                (self.cfg.min_fps + (self.cfg.max_fps - self.cfg.min_fps) * 0.65)
                    .clamp(self.cfg.min_fps, self.cfg.max_fps)
            };
            self.current_fps = target;
        } else {
            self.static_streak = self.static_streak.saturating_add(1);
            if self.static_streak >= self.cfg.idle_decay_ticks {
                self.current_fps = (self.current_fps - 0.75).max(self.cfg.min_fps);
            }
        }
        self.interval()
    }

    /// Record `DXGI_ERROR_WAIT_TIMEOUT`: no frame changed, decay rate gently without spinning.
    pub fn on_timeout(&mut self) -> Duration {
        self.static_streak = self.static_streak.saturating_add(1);
        if self.static_streak >= self.cfg.idle_decay_ticks {
            self.current_fps = (self.current_fps - 0.75).max(self.cfg.min_fps);
        }
        self.interval()
    }

    /// Backoff duration after `DXGI_ERROR_ACCESS_LOST` before recreating duplication.
    pub fn on_access_lost(&mut self) -> Duration {
        Duration::from_millis(self.cfg.recreate_backoff_ms.max(50))
    }

    /// Backoff duration during lock screen / RDP / UAC session transitions.
    pub fn on_session_unavailable(&mut self) -> Duration {
        self.current_fps = self.cfg.min_fps;
        self.static_streak = self.cfg.idle_decay_ticks;
        Duration::from_millis(self.cfg.session_backoff_ms.max(250))
    }

    pub fn interval(&self) -> Duration {
        let fps = self.current_fps.clamp(self.cfg.min_fps, self.cfg.max_fps);
        Duration::from_millis((1000.0 / fps).round().max(16.0) as u64)
    }

    pub fn acquire_timeout_ms(&self) -> u32 {
        self.cfg.acquire_timeout_ms.max(50)
    }
}
