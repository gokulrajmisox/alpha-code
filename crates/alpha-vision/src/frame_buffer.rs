//! Bounded circular in-memory frame buffer for continuous desktop perception.
//!
//! Pure safe Rust (`#![forbid(unsafe_code)]`). Strictly memory-only: zero disk writes.
//! Enforces BOTH frame-count cap and total byte budget so 4K captures never exhaust RAM.

use crate::dirty_regions::FrameDirtyDelta;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureBackendKind {
    Dxgi,
    GdiDwmFallback,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FrameMetadata {
    pub frame_id: u64,
    pub captured_at_ms: u64,
    pub monitor_index: u32,
    pub width: u32,
    pub height: u32,
    pub byte_len: usize,
    pub fingerprint: String,
    pub backend: CaptureBackendKind,
    pub active_window_title: Option<String>,
    pub active_window_id: Option<u64>,
    pub dirty_delta: FrameDirtyDelta,
}

#[derive(Clone, Debug)]
pub struct BufferedFrame {
    pub meta: FrameMetadata,
    /// Shared immutable BGRA8 pixel buffer (`width * height * 4`). Never written to disk.
    pub pixels_bgra: Arc<[u8]>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RingBufferStats {
    pub capacity_frames: usize,
    pub max_bytes: usize,
    pub current_frames: usize,
    pub current_bytes: usize,
    pub total_pushed: u64,
    pub total_evicted: u64,
}

pub struct BoundedFrameRing {
    capacity: usize,
    max_bytes: usize,
    frames: VecDeque<BufferedFrame>,
    current_bytes: usize,
    total_pushed: u64,
    total_evicted: u64,
}

impl Default for BoundedFrameRing {
    fn default() -> Self {
        // 8 frames max, 128 MiB hard memory ceiling (safe for 4K BGRA8 on 16 GiB RAM).
        Self::new(8, 128 * 1024 * 1024)
    }
}

impl BoundedFrameRing {
    pub fn new(capacity: usize, max_bytes: usize) -> Self {
        let cap = capacity.max(1);
        let budget = max_bytes.max(1);
        Self {
            capacity: cap,
            max_bytes: budget,
            frames: VecDeque::with_capacity(cap),
            current_bytes: 0,
            total_pushed: 0,
            total_evicted: 0,
        }
    }

    /// Push a new frame into the circular buffer, evicting oldest entries until both
    /// frame-count and byte-budget invariants hold.
    pub fn push(&mut self, frame: BufferedFrame) -> usize {
        let frame_bytes = frame.pixels_bgra.len();
        let mut evicted = 0usize;

        while !self.frames.is_empty()
            && (self.frames.len() >= self.capacity
                || self.current_bytes.saturating_add(frame_bytes) > self.max_bytes)
        {
            if let Some(old) = self.frames.pop_back() {
                self.current_bytes = self.current_bytes.saturating_sub(old.pixels_bgra.len());
                self.total_evicted = self.total_evicted.saturating_add(1);
                evicted += 1;
            }
        }

        // If a single frame exceeds the entire byte budget, refuse to blow the cap.
        if frame_bytes > self.max_bytes {
            self.total_evicted = self.total_evicted.saturating_add(1);
            return evicted + 1;
        }

        self.current_bytes = self.current_bytes.saturating_add(frame_bytes);
        self.frames.push_front(frame);
        self.total_pushed = self.total_pushed.saturating_add(1);
        evicted
    }

    pub fn latest(&self) -> Option<&BufferedFrame> {
        self.frames.front()
    }

    pub fn get_by_id(&self, frame_id: u64) -> Option<&BufferedFrame> {
        self.frames.iter().find(|f| f.meta.frame_id == frame_id)
    }

    pub fn metadata_history(&self) -> Vec<FrameMetadata> {
        self.frames.iter().map(|f| f.meta.clone()).collect()
    }

    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    pub fn stats(&self) -> RingBufferStats {
        RingBufferStats {
            capacity_frames: self.capacity,
            max_bytes: self.max_bytes,
            current_frames: self.frames.len(),
            current_bytes: self.current_bytes,
            total_pushed: self.total_pushed,
            total_evicted: self.total_evicted,
        }
    }

    pub fn clear(&mut self) {
        self.frames.clear();
        self.current_bytes = 0;
    }
}
