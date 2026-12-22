//! Dirty-rectangle and move-rectangle processing for DXGI Desktop Duplication.
//!
//! Pure safe Rust (`#![forbid(unsafe_code)]`). Clamps OS-supplied rectangles to
//! frame dimensions, merges overlapping/adjacent regions, computes coverage
//! ratios for adaptive capture scheduling, and applies incremental BGRA deltas
//! without unnecessary full-frame copies.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirtyRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl DirtyRect {
    pub fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub fn width(&self) -> i32 {
        (self.right - self.left).max(0)
    }

    pub fn height(&self) -> i32 {
        (self.bottom - self.top).max(0)
    }

    pub fn area(&self) -> u64 {
        (self.width() as u64) * (self.height() as u64)
    }

    pub fn is_empty(&self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }

    /// Clamp rectangle into `[0, frame_w] x [0, frame_h]`. Returns `None` if empty after clipping.
    pub fn clamp_to(&self, frame_w: u32, frame_h: u32) -> Option<Self> {
        let fw = frame_w.min(i32::MAX as u32) as i32;
        let fh = frame_h.min(i32::MAX as u32) as i32;
        let clamped = Self {
            left: self.left.clamp(0, fw),
            top: self.top.clamp(0, fh),
            right: self.right.clamp(0, fw),
            bottom: self.bottom.clamp(0, fh),
        };
        if clamped.is_empty() {
            None
        } else {
            Some(clamped)
        }
    }

    pub fn overlaps_or_touches(&self, other: &Self) -> bool {
        self.left <= other.right
            && self.right >= other.left
            && self.top <= other.bottom
            && self.bottom >= other.top
    }

    pub fn union(&self, other: &Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveRect {
    pub src_x: i32,
    pub src_y: i32,
    pub dst: DirtyRect,
}

impl MoveRect {
    /// Clamp both destination rectangle and implied source shift to frame bounds.
    pub fn clamp_to(&self, frame_w: u32, frame_h: u32) -> Option<Self> {
        let dst = self.dst.clamp_to(frame_w, frame_h)?;
        let dx = dst.left - self.dst.left;
        let dy = dst.top - self.dst.top;
        let src_x = self.src_x.saturating_add(dx);
        let src_y = self.src_y.saturating_add(dy);
        let fw = frame_w.min(i32::MAX as u32) as i32;
        let fh = frame_h.min(i32::MAX as u32) as i32;
        if src_x < 0 || src_y < 0 || src_x + dst.width() > fw || src_y + dst.height() > fh {
            return None;
        }
        Some(Self { src_x, src_y, dst })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FrameDirtyDelta {
    pub dirty_rects: Vec<DirtyRect>,
    pub move_rects: Vec<MoveRect>,
    pub merged_regions: Vec<DirtyRect>,
    pub dirty_pixel_area: u64,
    pub coverage_ratio: f32,
    pub requires_full_refresh: bool,
}

const FULL_REFRESH_COVERAGE_THRESHOLD: f32 = 0.65;

/// Normalize, clamp, merge overlapping/touching rectangles, and compute coverage ratio.
pub fn process_frame_metadata(
    raw_dirty: &[DirtyRect],
    raw_moves: &[MoveRect],
    frame_w: u32,
    frame_h: u32,
    force_full_frame: bool,
) -> FrameDirtyDelta {
    let total_area = ((frame_w as u64) * (frame_h as u64)).max(1);
    if force_full_frame && frame_w > 0 && frame_h > 0 {
        let full = DirtyRect::new(0, 0, frame_w as i32, frame_h as i32);
        return FrameDirtyDelta {
            dirty_rects: vec![full],
            move_rects: Vec::new(),
            merged_regions: vec![full],
            dirty_pixel_area: total_area,
            coverage_ratio: 1.0,
            requires_full_refresh: true,
        };
    }

    let dirty_rects: Vec<DirtyRect> = raw_dirty
        .iter()
        .filter_map(|r| r.clamp_to(frame_w, frame_h))
        .collect();
    let move_rects: Vec<MoveRect> = raw_moves
        .iter()
        .filter_map(|m| m.clamp_to(frame_w, frame_h))
        .collect();

    let mut all_changed: Vec<DirtyRect> = dirty_rects.clone();
    for mv in &move_rects {
        all_changed.push(mv.dst);
    }

    let merged_regions = merge_overlapping_rects(&all_changed);
    let dirty_pixel_area = merged_regions
        .iter()
        .map(DirtyRect::area)
        .fold(0u64, u64::saturating_add)
        .min(total_area);
    let coverage_ratio = (dirty_pixel_area as f64 / total_area as f64).clamp(0.0, 1.0) as f32;
    let requires_full_refresh = coverage_ratio >= FULL_REFRESH_COVERAGE_THRESHOLD;

    FrameDirtyDelta {
        dirty_rects,
        move_rects,
        merged_regions,
        dirty_pixel_area,
        coverage_ratio,
        requires_full_refresh,
    }
}

/// Iteratively merge overlapping or edge-adjacent rectangles into disjoint bounds.
pub fn merge_overlapping_rects(input: &[DirtyRect]) -> Vec<DirtyRect> {
    let mut rects: Vec<DirtyRect> = input.iter().copied().filter(|r| !r.is_empty()).collect();
    if rects.len() <= 1 {
        return rects;
    }

    let mut merged_any = true;
    while merged_any {
        merged_any = false;
        let mut i = 0;
        while i < rects.len() {
            let mut j = i + 1;
            while j < rects.len() {
                if rects[i].overlaps_or_touches(&rects[j]) {
                    let combined = rects[i].union(&rects[j]);
                    rects[i] = combined;
                    rects.remove(j);
                    merged_any = true;
                } else {
                    j += 1;
                }
            }
            i += 1;
        }
    }
    rects
}

/// Apply move rectangles (using a snapshot copy to handle overlapping src/dst safely)
/// and dirty rectangles from `src_bgra` onto `dst_bgra` (both `width * height * 4`).
pub fn apply_bgra_delta(
    dst_bgra: &mut [u8],
    src_bgra: &[u8],
    width: u32,
    height: u32,
    delta: &FrameDirtyDelta,
) -> bool {
    let stride = (width as usize).saturating_mul(4);
    let expected = stride.saturating_mul(height as usize);
    if expected == 0 || dst_bgra.len() < expected || src_bgra.len() < expected {
        return false;
    }

    if delta.requires_full_refresh {
        dst_bgra[..expected].copy_from_slice(&src_bgra[..expected]);
        return true;
    }

    // Apply move rectangles from previous frame snapshot so overlapping moves never corrupt pixels.
    if !delta.move_rects.is_empty() {
        let prev_snapshot = dst_bgra[..expected].to_vec();
        for mv in &delta.move_rects {
            let Some(clamped) = mv.clamp_to(width, height) else {
                continue;
            };
            let w_bytes = (clamped.dst.width() as usize) * 4;
            let h = clamped.dst.height() as usize;
            for row in 0..h {
                let sy = (clamped.src_y as usize) + row;
                let dy = (clamped.dst.top as usize) + row;
                let s_off = sy * stride + (clamped.src_x as usize) * 4;
                let d_off = dy * stride + (clamped.dst.left as usize) * 4;
                dst_bgra[d_off..d_off + w_bytes].copy_from_slice(&prev_snapshot[s_off..s_off + w_bytes]);
            }
        }
    }

    // Copy updated dirty rectangles from current frame staging buffer.
    for rect in &delta.dirty_rects {
        let Some(clamped) = rect.clamp_to(width, height) else {
            continue;
        };
        let w_bytes = (clamped.width() as usize) * 4;
        let h = clamped.height() as usize;
        for row in 0..h {
            let y = (clamped.top as usize) + row;
            let off = y * stride + (clamped.left as usize) * 4;
            dst_bgra[off..off + w_bytes].copy_from_slice(&src_bgra[off..off + w_bytes]);
        }
    }

    true
}
