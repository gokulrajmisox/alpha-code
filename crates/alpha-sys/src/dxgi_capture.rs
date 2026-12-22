//! Native Windows DXGI Desktop Duplication behind safe RAII wrappers.
//!
//! All `unsafe` COM calls live strictly in this module with `// SAFETY:` comments.
//! Key correctness invariants:
//! - Creates the D3D11 device on the **exact adapter** owning the target `IDXGIOutput`
//!   so hybrid iGPU + dGPU laptops (e.g. AMD + NVIDIA) work without `DXGI_ERROR_UNSUPPORTED`.
//! - Every successful `AcquireNextFrame` is guarded by `AcquiredFrameGuard` whose `Drop`
//!   always calls `ReleaseFrame()`, even on early returns or panics.
//! - Every `ID3D11DeviceContext::Map` is guarded by `StagingMapGuard` whose `Drop`
//!   always calls `Unmap()`.
//! - Handles `DXGI_ERROR_WAIT_TIMEOUT`, `DXGI_ERROR_ACCESS_LOST`,
//!   `DXGI_ERROR_SESSION_DISCONNECTED`, `DXGI_ERROR_ACCESS_DENIED`, and
//!   `DXGI_ERROR_MORE_DATA` cleanly without busy spinning.
//! - Zero disk I/O: all readback stays strictly in memory.

use std::mem::size_of;
use std::slice;

use windows::core::Interface;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Resource, ID3D11Texture2D,
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE,
    D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory1, IDXGIOutput1, IDXGIOutputDuplication,
    IDXGIResource, DXGI_ERROR_ACCESS_DENIED, DXGI_ERROR_ACCESS_LOST, DXGI_ERROR_MORE_DATA,
    DXGI_ERROR_SESSION_DISCONNECTED, DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO,
    DXGI_OUTDUPL_MOVE_RECT,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DxgiRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DxgiMoveRect {
    pub src_x: i32,
    pub src_y: i32,
    pub dst: DxgiRect,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DxgiOutputDescriptor {
    pub adapter_index: u32,
    pub output_index: u32,
    pub global_index: u32,
    pub device_name: String,
    pub bounds: DxgiRect,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug)]
pub struct DxgiFrame {
    pub output_index: u32,
    pub width: u32,
    pub height: u32,
    pub bounds: DxgiRect,
    pub accumulated_frames: u32,
    pub pointer_visible: bool,
    pub dirty_rects: Vec<DxgiRect>,
    pub move_rects: Vec<DxgiMoveRect>,
    pub pixels_bgra: Vec<u8>,
}

#[derive(Clone, Debug)]
pub enum DxgiAcquireOutcome {
    Frame(DxgiFrame),
    /// `DXGI_ERROR_WAIT_TIMEOUT`: desktop did not present a new frame within timeout.
    Timeout,
    /// Only pointer/cursor state changed without desktop pixel changes.
    CursorOnly {
        pointer_visible: bool,
    },
    /// `DXGI_ERROR_ACCESS_LOST`: mode change, fullscreen app, display topology change, or lock.
    AccessLost(String),
    /// `DXGI_ERROR_SESSION_DISCONNECTED` or `DXGI_ERROR_ACCESS_DENIED`: locked desktop / UAC / RDP.
    SessionUnavailable(String),
    /// Non-fatal unsupported pixel format or driver error; caller should fall back to GDI/DWM.
    FallbackRecommended(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DxgiInitError {
    NoOutput(String),
    AccessDenied(String),
    SessionDisconnected(String),
    Unsupported(String),
    Driver(String),
}

impl std::fmt::Display for DxgiInitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoOutput(m)
            | Self::AccessDenied(m)
            | Self::SessionDisconnected(m)
            | Self::Unsupported(m)
            | Self::Driver(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for DxgiInitError {}

/// RAII guard guaranteeing `IDXGIOutputDuplication::ReleaseFrame` runs on every exit path.
/// Holds a cloned COM ref so callers can freely borrow `&mut self` buffers while frame is held.
struct AcquiredFrameGuard {
    duplication: IDXGIOutputDuplication,
}

impl Drop for AcquiredFrameGuard {
    fn drop(&mut self) {
        // SAFETY: constructed strictly after `AcquireNextFrame` returned `Ok(())`,
        // and released exactly once before the next acquire or duplicator drop.
        unsafe {
            let _ = self.duplication.ReleaseFrame();
        }
    }
}

/// RAII guard guaranteeing `ID3D11DeviceContext::Unmap` runs on every exit path.
struct StagingMapGuard<'a> {
    context: &'a ID3D11DeviceContext,
    staging: &'a ID3D11Texture2D,
}

impl Drop for StagingMapGuard<'_> {
    fn drop(&mut self) {
        // SAFETY: constructed strictly after `context.Map` succeeded on subresource 0.
        unsafe {
            self.context.Unmap(self.staging, 0);
        }
    }
}

fn wide_name_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Enumerate all attached desktop DXGI outputs across all hardware adapters.
pub fn enumerate_dxgi_outputs() -> Result<Vec<DxgiOutputDescriptor>, DxgiInitError> {
    // SAFETY: `CreateDXGIFactory1` creates a ref-counted COM factory owned locally.
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }
        .map_err(|e| DxgiInitError::Driver(format!("CreateDXGIFactory1 failed: {e}")))?;

    let mut out = Vec::new();
    let mut global_index = 0u32;
    let mut adapter_index = 0u32;

    loop {
        // SAFETY: enumerates adapters sequentially until `DXGI_ERROR_NOT_FOUND`.
        let adapter: IDXGIAdapter1 = match unsafe { factory.EnumAdapters1(adapter_index) } {
            Ok(a) => a,
            Err(_) => break,
        };
        let mut output_index = 0u32;
        loop {
            // SAFETY: enumerates outputs sequentially until `DXGI_ERROR_NOT_FOUND`.
            let output = match unsafe { adapter.EnumOutputs(output_index) } {
                Ok(o) => o,
                Err(_) => break,
            };
            // SAFETY: `GetDesc` fills a plain POD `DXGI_OUTPUT_DESC`.
            if let Ok(desc) = unsafe { output.GetDesc() } {
                if desc.AttachedToDesktop.as_bool() {
                    let r = desc.DesktopCoordinates;
                    let width = (r.right - r.left).max(0) as u32;
                    let height = (r.bottom - r.top).max(0) as u32;
                    if width > 0 && height > 0 {
                        out.push(DxgiOutputDescriptor {
                            adapter_index,
                            output_index,
                            global_index,
                            device_name: wide_name_to_string(&desc.DeviceName),
                            bounds: DxgiRect {
                                left: r.left,
                                top: r.top,
                                right: r.right,
                                bottom: r.bottom,
                            },
                            width,
                            height,
                        });
                        global_index += 1;
                    }
                }
            }
            output_index += 1;
        }
        adapter_index += 1;
    }
    Ok(out)
}

/// Thread-confined native DXGI Desktop Duplication session.
///
/// Intentionally NOT `Send` (owns COM `ID3D11DeviceContext` directly); run continuous
/// capture on a dedicated OS thread or single-thread caller.
pub struct DxgiDuplicator {
    output_index: u32,
    bounds: DxgiRect,
    device_name: String,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    duplication: IDXGIOutputDuplication,
    staging: Option<ID3D11Texture2D>,
    staging_dims: (u32, u32, DXGI_FORMAT),
    dirty_buf: Vec<RECT>,
    move_buf: Vec<DXGI_OUTDUPL_MOVE_RECT>,
    #[allow(dead_code)]
    adapter_index: u32,
}

impl DxgiDuplicator {
    /// Initialize DXGI duplication on the specified attached desktop output index (0 = primary).
    pub fn new(target_output_index: u32) -> Result<Self, DxgiInitError> {
        let outputs = enumerate_dxgi_outputs()?;
        let desc = outputs
            .iter()
            .find(|o| o.global_index == target_output_index)
            .or_else(|| outputs.first())
            .cloned()
            .ok_or_else(|| {
                DxgiInitError::NoOutput("No attached DXGI desktop outputs found.".to_string())
            })?;

        // SAFETY: re-acquires the exact owning adapter and output discovered above.
        let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }
            .map_err(|e| DxgiInitError::Driver(format!("CreateDXGIFactory1 failed: {e}")))?;
        let adapter: IDXGIAdapter1 = unsafe { factory.EnumAdapters1(desc.adapter_index) }
            .map_err(|e| DxgiInitError::NoOutput(format!("EnumAdapters1 failed: {e}")))?;
        let output = unsafe { adapter.EnumOutputs(desc.output_index) }
            .map_err(|e| DxgiInitError::NoOutput(format!("EnumOutputs failed: {e}")))?;
        let output1: IDXGIOutput1 = output
            .cast()
            .map_err(|e| DxgiInitError::Unsupported(format!("IDXGIOutput1 unsupported: {e}")))?;

        let feature_levels = [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0];
        let mut device_opt: Option<ID3D11Device> = None;
        let mut context_opt: Option<ID3D11DeviceContext> = None;

        // Create device on the exact adapter owning the target output (hybrid iGPU+dGPU safe).
        // SAFETY: valid adapter ref, valid stack pointers for out-params, standard SDK version.
        unsafe {
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                None,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&feature_levels),
                D3D11_SDK_VERSION,
                Some(&mut device_opt),
                None,
                Some(&mut context_opt),
            )
        }
        .map_err(|e| DxgiInitError::Driver(format!("D3D11CreateDevice failed: {e}")))?;

        let device = device_opt.ok_or_else(|| {
            DxgiInitError::Driver("D3D11CreateDevice returned null device.".to_string())
        })?;
        let context = context_opt.ok_or_else(|| {
            DxgiInitError::Driver("D3D11CreateDevice returned null context.".to_string())
        })?;

        // SAFETY: valid D3D11 device created on the owning adapter.
        let duplication = unsafe { output1.DuplicateOutput(&device) }.map_err(|e| {
            let hr = e.code();
            if hr == DXGI_ERROR_ACCESS_DENIED {
                DxgiInitError::AccessDenied(format!("DXGI DuplicateOutput denied (locked/UAC): {e}"))
            } else if hr == DXGI_ERROR_SESSION_DISCONNECTED {
                DxgiInitError::SessionDisconnected(format!("DXGI session disconnected: {e}"))
            } else if hr.0 == 0x887A0004_u32 as i32 || hr.0 == 0x80070057_u32 as i32 {
                DxgiInitError::Unsupported(format!("DXGI DuplicateOutput unsupported: {e}"))
            } else {
                DxgiInitError::Driver(format!("DXGI DuplicateOutput failed (hr=0x{:08x}): {e}", hr.0))
            }
        })?;

        Ok(Self {
            output_index: desc.global_index,
            bounds: desc.bounds,
            device_name: desc.device_name,
            device,
            context,
            duplication,
            staging: None,
            staging_dims: (0, 0, DXGI_FORMAT(0)),
            dirty_buf: Vec::new(),
            move_buf: Vec::new(),
            adapter_index: desc.adapter_index,
        })
    }

    pub fn output_index(&self) -> u32 {
        self.output_index
    }

    pub fn device_name(&self) -> &str {
        &self.device_name
    }

    pub fn bounds(&self) -> DxgiRect {
        self.bounds
    }

    fn ensure_staging(
        &mut self,
        width: u32,
        height: u32,
        format: DXGI_FORMAT,
    ) -> Result<&ID3D11Texture2D, String> {
        if self.staging.is_some() && self.staging_dims == (width, height, format) {
            return Ok(self.staging.as_ref().expect("checked is_some"));
        }
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        desc.Width = width;
        desc.Height = height;
        desc.MipLevels = 1;
        desc.ArraySize = 1;
        desc.Format = format;
        desc.SampleDesc.Count = 1;
        desc.Usage = D3D11_USAGE_STAGING;
        desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;

        let mut tex_opt: Option<ID3D11Texture2D> = None;
        // SAFETY: valid device and initialized POD descriptor with valid out-pointer.
        unsafe {
            self.device
                .CreateTexture2D(&desc, None, Some(&mut tex_opt))
        }
        .map_err(|e| format!("CreateTexture2D staging failed: {e}"))?;
        let tex = tex_opt.ok_or_else(|| "CreateTexture2D returned null texture.".to_string())?;
        self.staging = Some(tex);
        self.staging_dims = (width, height, format);
        Ok(self.staging.as_ref().expect("just inserted"))
    }

    fn read_metadata(
        &mut self,
        total_meta_bytes: u32,
    ) -> (Vec<DxgiMoveRect>, Vec<DxgiRect>) {
        if total_meta_bytes == 0 {
            return (Vec::new(), Vec::new());
        }

        // 1. Move rectangles (handles DXGI_ERROR_MORE_DATA by growing buffer).
        let mut move_bytes = total_meta_bytes as usize;
        let move_rects = loop {
            let cap = (move_bytes / size_of::<DXGI_OUTDUPL_MOVE_RECT>()).max(1);
            if self.move_buf.len() < cap {
                self.move_buf.resize(cap, DXGI_OUTDUPL_MOVE_RECT::default());
            }
            let buf_bytes = (self.move_buf.len() * size_of::<DXGI_OUTDUPL_MOVE_RECT>()) as u32;
            let mut required = 0u32;
            // SAFETY: valid slice pointer & byte count matching `self.move_buf`.
            let res = unsafe {
                self.duplication.GetFrameMoveRects(
                    buf_bytes,
                    self.move_buf.as_mut_ptr(),
                    &mut required,
                )
            };
            match res {
                Ok(()) => {
                    let count = (required as usize) / size_of::<DXGI_OUTDUPL_MOVE_RECT>();
                    break self.move_buf[..count.min(self.move_buf.len())]
                        .iter()
                        .map(|m| DxgiMoveRect {
                            src_x: m.SourcePoint.x,
                            src_y: m.SourcePoint.y,
                            dst: DxgiRect {
                                left: m.DestinationRect.left,
                                top: m.DestinationRect.top,
                                right: m.DestinationRect.right,
                                bottom: m.DestinationRect.bottom,
                            },
                        })
                        .collect();
                }
                Err(e) if e.code() == DXGI_ERROR_MORE_DATA && required as usize > move_bytes => {
                    move_bytes = required as usize;
                }
                Err(_) => break Vec::new(),
            }
        };

        // 2. Dirty rectangles (handles DXGI_ERROR_MORE_DATA by growing buffer).
        let mut dirty_bytes = total_meta_bytes as usize;
        let dirty_rects = loop {
            let cap = (dirty_bytes / size_of::<RECT>()).max(1);
            if self.dirty_buf.len() < cap {
                self.dirty_buf.resize(cap, RECT::default());
            }
            let buf_bytes = (self.dirty_buf.len() * size_of::<RECT>()) as u32;
            let mut required = 0u32;
            // SAFETY: valid slice pointer & byte count matching `self.dirty_buf`.
            let res = unsafe {
                self.duplication.GetFrameDirtyRects(
                    buf_bytes,
                    self.dirty_buf.as_mut_ptr(),
                    &mut required,
                )
            };
            match res {
                Ok(()) => {
                    let count = (required as usize) / size_of::<RECT>();
                    break self.dirty_buf[..count.min(self.dirty_buf.len())]
                        .iter()
                        .map(|r| DxgiRect {
                            left: r.left,
                            top: r.top,
                            right: r.right,
                            bottom: r.bottom,
                        })
                        .collect();
                }
                Err(e) if e.code() == DXGI_ERROR_MORE_DATA && required as usize > dirty_bytes => {
                    dirty_bytes = required as usize;
                }
                Err(_) => break Vec::new(),
            }
        };

        (move_rects, dirty_rects)
    }

    /// Acquire one desktop frame via `IDXGIOutputDuplication::AcquireNextFrame`.
    /// Always releases the acquired DXGI frame before returning (via RAII guard).
    pub fn acquire_next_frame(&mut self, timeout_ms: u32) -> DxgiAcquireOutcome {
        let mut buf = Vec::new();
        self.acquire_next_frame_into(timeout_ms, &mut buf)
    }

    /// Acquire one desktop frame writing BGRA pixels into `reuse_buf` (reusing its heap
    /// allocation across ticks when dimensions match to eliminate ~41 MB/s allocation churn).
    /// Always releases the acquired DXGI frame before returning (via RAII guard).
    pub fn acquire_next_frame_into(
        &mut self,
        timeout_ms: u32,
        reuse_buf: &mut Vec<u8>,
    ) -> DxgiAcquireOutcome {
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut resource_opt: Option<IDXGIResource> = None;

        // SAFETY: valid duplication object and initialized out-pointers.
        let acquire_res = unsafe {
            self.duplication
                .AcquireNextFrame(timeout_ms, &mut info, &mut resource_opt)
        };
        if let Err(e) = acquire_res {
            let hr = e.code();
            return if hr == DXGI_ERROR_WAIT_TIMEOUT {
                DxgiAcquireOutcome::Timeout
            } else if hr == DXGI_ERROR_ACCESS_LOST {
                DxgiAcquireOutcome::AccessLost(format!("DXGI_ERROR_ACCESS_LOST: {e}"))
            } else if hr == DXGI_ERROR_SESSION_DISCONNECTED || hr == DXGI_ERROR_ACCESS_DENIED {
                DxgiAcquireOutcome::SessionUnavailable(format!(
                    "DXGI session unavailable (hr=0x{:08x}): {e}",
                    hr.0
                ))
            } else {
                DxgiAcquireOutcome::FallbackRecommended(format!(
                    "DXGI AcquireNextFrame failed (hr=0x{:08x}): {e}",
                    hr.0
                ))
            };
        }

        // RAII guard ensures `ReleaseFrame()` runs on EVERY exit path below!
        let _frame_guard = AcquiredFrameGuard {
            duplication: self.duplication.clone(),
        };

        // Cursor-only updates have LastPresentTime == 0 and no metadata changes.
        if info.LastPresentTime == 0 && info.TotalMetadataBufferSize == 0 && info.AccumulatedFrames == 0 {
            return DxgiAcquireOutcome::CursorOnly {
                pointer_visible: info.PointerPosition.Visible.as_bool(),
            };
        }

        let Some(resource) = resource_opt else {
            return DxgiAcquireOutcome::Timeout;
        };
        let tex: ID3D11Texture2D = match resource.cast() {
            Ok(t) => t,
            Err(e) => {
                return DxgiAcquireOutcome::FallbackRecommended(format!(
                    "Desktop resource is not ID3D11Texture2D: {e}"
                ));
            }
        };

        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: `GetDesc` fills POD descriptor from a valid `ID3D11Texture2D`.
        unsafe { tex.GetDesc(&mut desc) };
        let width = desc.Width;
        let height = desc.Height;
        let fmt = desc.Format;
        if width == 0 || height == 0 {
            return DxgiAcquireOutcome::Timeout;
        }
        if fmt != DXGI_FORMAT_B8G8R8A8_UNORM && fmt != DXGI_FORMAT_R8G8B8A8_UNORM {
            return DxgiAcquireOutcome::FallbackRecommended(format!(
                "Unsupported DXGI desktop pixel format: {:?}",
                fmt.0
            ));
        }

        let (move_rects, dirty_rects) = self.read_metadata(info.TotalMetadataBufferSize);

        // Clone staging handle locally so borrow checker permits borrowing `self.context`.
        let staging = match self.ensure_staging(width, height, fmt) {
            Ok(s) => s.clone(),
            Err(e) => return DxgiAcquireOutcome::FallbackRecommended(e),
        };
        let dst_res: ID3D11Resource = match staging.cast() {
            Ok(r) => r,
            Err(e) => return DxgiAcquireOutcome::FallbackRecommended(format!("staging cast: {e}")),
        };
        let src_res: ID3D11Resource = match tex.cast() {
            Ok(r) => r,
            Err(e) => return DxgiAcquireOutcome::FallbackRecommended(format!("src cast: {e}")),
        };

        // SAFETY: both resources have identical dimensions and format on the same D3D11 device.
        unsafe {
            self.context.CopyResource(&dst_res, &src_res);
        }

        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: `staging` was created with `D3D11_USAGE_STAGING | D3D11_CPU_ACCESS_READ`.
        if let Err(e) = unsafe {
            self.context
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
        } {
            return DxgiAcquireOutcome::FallbackRecommended(format!("Staging Map failed: {e}"));
        }
        let _map_guard = StagingMapGuard {
            context: &self.context,
            staging: &staging,
        };

        if mapped.pData.is_null() {
            return DxgiAcquireOutcome::FallbackRecommended("Staging Map returned null pData.".to_string());
        }

        let row_bytes = (width as usize).saturating_mul(4);
        let pitch = mapped.RowPitch as usize;
        if pitch < row_bytes {
            return DxgiAcquireOutcome::FallbackRecommended(format!(
                "Invalid DXGI RowPitch ({pitch}) < row_bytes ({row_bytes})."
            ));
        }
        let needed = row_bytes.saturating_mul(height as usize);
        if reuse_buf.len() != needed {
            reuse_buf.resize(needed, 0u8);
        }
        // SAFETY: `pData` points to `height * pitch` readable mapped bytes until `_map_guard` drops.
        let src_bytes = unsafe {
            slice::from_raw_parts(mapped.pData as *const u8, pitch.saturating_mul(height as usize))
        };

        if fmt == DXGI_FORMAT_B8G8R8A8_UNORM {
            for y in 0..height as usize {
                let s = y * pitch;
                let d = y * row_bytes;
                reuse_buf[d..d + row_bytes].copy_from_slice(&src_bytes[s..s + row_bytes]);
            }
        } else {
            // Convert RGBA8 -> BGRA8 row-by-row.
            for y in 0..height as usize {
                let s = y * pitch;
                let d = y * row_bytes;
                for x in 0..width as usize {
                    let so = s + x * 4;
                    let doff = d + x * 4;
                    reuse_buf[doff] = src_bytes[so + 2];
                    reuse_buf[doff + 1] = src_bytes[so + 1];
                    reuse_buf[doff + 2] = src_bytes[so];
                    reuse_buf[doff + 3] = src_bytes[so + 3];
                }
            }
        }

        let pixels_bgra = std::mem::take(reuse_buf);
        DxgiAcquireOutcome::Frame(DxgiFrame {
            output_index: self.output_index,
            width,
            height,
            bounds: self.bounds,
            accumulated_frames: info.AccumulatedFrames,
            pointer_visible: info.PointerPosition.Visible.as_bool(),
            dirty_rects,
            move_rects,
            pixels_bgra,
        })
    }
}


