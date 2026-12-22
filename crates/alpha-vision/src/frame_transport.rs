//! Bounded non-blocking in-memory frame transport for Alpha Vision perception.
//!
//! Pure safe Rust (`#![forbid(unsafe_code)]`).
//! - Never writes continuous frames to disk.
//! - Never blocks capture waiting for slow vision/model inference.
//! - Drops stale frames automatically under backpressure and tracks exact counters.

use crate::frame_buffer::BufferedFrame;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::Notify;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameTransportStats {
    pub capacity: usize,
    pub queued_frames: usize,
    pub published_count: u64,
    pub delivered_count: u64,
    pub dropped_stale_count: u64,
}

struct QueueState {
    capacity: usize,
    queue: VecDeque<BufferedFrame>,
}

/// Thread-safe bounded transport where producers NEVER block; if consumers fall behind,
/// the oldest queued frame is dropped to preserve real-time freshness.
#[derive(Clone)]
pub struct InMemoryFrameTransport {
    state: Arc<Mutex<QueueState>>,
    notify: Arc<Notify>,
    published_count: Arc<AtomicU64>,
    delivered_count: Arc<AtomicU64>,
    dropped_stale_count: Arc<AtomicU64>,
}

impl Default for InMemoryFrameTransport {
    fn default() -> Self {
        Self::new(4)
    }
}

impl InMemoryFrameTransport {
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.max(1);
        Self {
            state: Arc::new(Mutex::new(QueueState {
                capacity: cap,
                queue: VecDeque::with_capacity(cap),
            })),
            notify: Arc::new(Notify::new()),
            published_count: Arc::new(AtomicU64::new(0)),
            delivered_count: Arc::new(AtomicU64::new(0)),
            dropped_stale_count: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Publish a frame without blocking. Drops the oldest frame if the queue is full.
    /// Returns `true` if a stale frame was dropped due to backpressure.
    pub fn publish_drop_oldest(&self, frame: BufferedFrame) -> bool {
        let dropped = if let Ok(mut guard) = self.state.lock() {
            let mut evicted = false;
            while guard.queue.len() >= guard.capacity {
                guard.queue.pop_front();
                self.dropped_stale_count.fetch_add(1, Ordering::Relaxed);
                evicted = true;
            }
            guard.queue.push_back(frame);
            self.published_count.fetch_add(1, Ordering::Relaxed);
            evicted
        } else {
            false
        };
        self.notify.notify_waiters();
        dropped
    }

    /// Non-blocking pop of the oldest pending frame.
    pub fn try_recv(&self) -> Option<BufferedFrame> {
        let item = self.state.lock().ok()?.queue.pop_front();
        if item.is_some() {
            self.delivered_count.fetch_add(1, Ordering::Relaxed);
        }
        item
    }

    /// Non-blocking drain returning ONLY the newest frame and counting skipped stale ones.
    pub fn take_latest(&self) -> Option<BufferedFrame> {
        let mut guard = self.state.lock().ok()?;
        let latest = guard.queue.pop_back()?;
        let skipped = guard.queue.len() as u64;
        if skipped > 0 {
            guard.queue.clear();
            self.dropped_stale_count.fetch_add(skipped, Ordering::Relaxed);
        }
        self.delivered_count.fetch_add(1, Ordering::Relaxed);
        Some(latest)
    }

    /// Async receive waiting cleanly until a frame arrives (never spins).
    pub async fn recv(&self) -> BufferedFrame {
        loop {
            if let Some(frame) = self.try_recv() {
                return frame;
            }
            self.notify.notified().await;
        }
    }

    pub fn stats(&self) -> FrameTransportStats {
        let (capacity, queued_frames) = self
            .state
            .lock()
            .map(|g| (g.capacity, g.queue.len()))
            .unwrap_or((0, 0));
        FrameTransportStats {
            capacity,
            queued_frames,
            published_count: self.published_count.load(Ordering::Relaxed),
            delivered_count: self.delivered_count.load(Ordering::Relaxed),
            dropped_stale_count: self.dropped_stale_count.load(Ordering::Relaxed),
        }
    }
}
