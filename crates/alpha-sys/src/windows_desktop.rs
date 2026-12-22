//! Safe Win32 wrappers for desktop perception, window focus, and input injection.
//!
//! All GDI handles (`HDC`, `HBITMAP`) are owned by RAII `Drop` guards so early
//! returns never leak kernel objects.

use std::io;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, EnumDisplayMonitors, GetDC, GetDIBits,
    GetMonitorInfoW, HBITMAP, HDC, HMONITOR, MONITORINFOEXW, ReleaseDC,
    SRCCOPY, SelectObject,
};
const MONITORINFOF_PRIMARY: u32 = 1;
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetLastInputInfo, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, LASTINPUTINFO, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP,
    MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK,
    MOUSEEVENTF_WHEEL, MOUSEINPUT, SendInput, VK_CONTROL, VK_ESCAPE, VK_LBUTTON, VK_LWIN,
    VK_MBUTTON, VK_MENU, VK_RBUTTON, VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindowRect,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_RESTORE,
    SetForegroundWindow, SetWindowDisplayAffinity, ShowWindow, WDA_EXCLUDEFROMCAPTURE,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DesktopRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MonitorDescriptor {
    pub id: String,
    pub name: String,
    pub rect: DesktopRect,
    pub work_area: DesktopRect,
    pub is_primary: bool,
    pub scale_factor: f64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowDescriptor {
    pub id: u64,
    pub title: String,
    pub pid: u32,
    pub rect: DesktopRect,
    pub is_visible: bool,
    pub is_minimized: bool,
    pub is_foreground: bool,
}

#[derive(Clone, Debug)]
pub struct CapturedBgra {
    pub width: u32,
    pub height: u32,
    pub rect: DesktopRect,
    pub pixels_bgra: Vec<u8>,
}

struct ScreenDc(HDC);

impl Drop for ScreenDc {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was obtained from `GetDC(null_mut())`.
            unsafe {
                ReleaseDC(null_mut(), self.0);
            }
        }
    }
}

struct MemoryDc(HDC);

impl Drop for MemoryDc {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was obtained from `CreateCompatibleDC`.
            unsafe {
                DeleteDC(self.0);
            }
        }
    }
}

struct OwnedBitmap(HBITMAP);

impl Drop for OwnedBitmap {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was created by `CreateCompatibleBitmap` and is no longer selected.
            unsafe {
                DeleteObject(self.0 as _);
            }
        }
    }
}

fn rect_from_win32(r: &RECT) -> DesktopRect {
    DesktopRect {
        x: r.left,
        y: r.top,
        width: (r.right - r.left).max(0),
        height: (r.bottom - r.top).max(0),
    }
}

pub fn virtual_screen_rect() -> DesktopRect {
    // SAFETY: `GetSystemMetrics` is thread-safe and takes integer constants.
    let (x, y, w, h) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    DesktopRect {
        x,
        y,
        width: w.max(1),
        height: h.max(1),
    }
}

pub fn enumerate_monitors() -> io::Result<Vec<MonitorDescriptor>> {
    struct Ctx {
        monitors: Vec<MonitorDescriptor>,
    }

    // SAFETY: Called by `EnumDisplayMonitors` with valid `HMONITOR` and `&mut Ctx` in `lparam`.
    unsafe extern "system" fn enum_proc(
        hmon: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        // SAFETY: `lparam` points to `Ctx` alive for the duration of `EnumDisplayMonitors`.
        let ctx = unsafe { &mut *(lparam as *mut Ctx) };
        let mut info: MONITORINFOEXW = unsafe { zeroed() };
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        // SAFETY: `info` is properly initialized with `cbSize`.
        if unsafe { GetMonitorInfoW(hmon, &mut info as *mut MONITORINFOEXW as *mut _) } != 0 {
            let mut dpi_x: u32 = 96;
            let mut dpi_y: u32 = 96;
            // SAFETY: `GetDpiForMonitor` writes into valid stack `u32` pointers.
            let _ = unsafe {
                GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y)
            };
            let len = info
                .szDevice
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(info.szDevice.len());
            let name = String::from_utf16_lossy(&info.szDevice[..len]);
            let idx = ctx.monitors.len();
            ctx.monitors.push(MonitorDescriptor {
                id: format!("monitor-{}", idx),
                name: if name.is_empty() {
                    format!("Display {}", idx + 1)
                } else {
                    name
                },
                rect: rect_from_win32(&info.monitorInfo.rcMonitor),
                work_area: rect_from_win32(&info.monitorInfo.rcWork),
                is_primary: (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0,
                scale_factor: (dpi_x.max(96) as f64) / 96.0,
            });
        }
        1
    }

    let mut ctx = Ctx {
        monitors: Vec::new(),
    };
    // SAFETY: `enum_proc` and `&mut ctx` remain valid for the synchronous callback loop.
    let ok = unsafe {
        EnumDisplayMonitors(
            null_mut(),
            null(),
            Some(enum_proc),
            (&mut ctx as *mut Ctx) as LPARAM,
        )
    };
    if ok == 0 && ctx.monitors.is_empty() {
        return Err(io::Error::last_os_error());
    }
    Ok(ctx.monitors)
}

fn read_window_descriptor(hwnd: HWND, foreground: HWND) -> Option<WindowDescriptor> {
    // SAFETY: `hwnd` is a window handle supplied by `EnumWindows` or `GetForegroundWindow`.
    let visible = unsafe { IsWindowVisible(hwnd) } != 0;
    if !visible {
        return None;
    }
    // SAFETY: `GetWindowTextLengthW` takes a valid `HWND`.
    let title_len = unsafe { GetWindowTextLengthW(hwnd) };
    if title_len <= 0 {
        return None;
    }
    let mut buf = vec![0u16; (title_len as usize) + 1];
    // SAFETY: `buf` has capacity `title_len + 1`.
    let copied = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if copied <= 0 {
        return None;
    }
    let title = String::from_utf16_lossy(&buf[..copied as usize]);
    let mut rect: RECT = unsafe { zeroed() };
    // SAFETY: `rect` is a valid out pointer.
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return None;
    }
    let wrect = rect_from_win32(&rect);
    if wrect.width <= 0 || wrect.height <= 0 {
        return None;
    }
    let mut pid = 0u32;
    // SAFETY: `pid` is a valid out pointer.
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
    }
    // SAFETY: `IsIconic` takes a valid `HWND`.
    let is_minimized = unsafe { IsIconic(hwnd) } != 0;
    Some(WindowDescriptor {
        id: hwnd as usize as u64,
        title,
        pid,
        rect: wrect,
        is_visible: visible,
        is_minimized,
        is_foreground: hwnd == foreground,
    })
}

pub fn foreground_window() -> Option<WindowDescriptor> {
    // SAFETY: `GetForegroundWindow` returns the current foreground `HWND` or null.
    let fg = unsafe { GetForegroundWindow() };
    if fg.is_null() {
        return None;
    }
    read_window_descriptor(fg, fg)
}

pub fn enumerate_windows() -> io::Result<Vec<WindowDescriptor>> {
    struct Ctx {
        foreground: HWND,
        windows: Vec<WindowDescriptor>,
    }

    // SAFETY: Called synchronously by `EnumWindows` with valid `HWND` and `&mut Ctx`.
    unsafe extern "system" fn enum_win_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` points to `Ctx` alive for the `EnumWindows` call.
        let ctx = unsafe { &mut *(lparam as *mut Ctx) };
        if let Some(desc) = read_window_descriptor(hwnd, ctx.foreground) {
            ctx.windows.push(desc);
        }
        1
    }

    // SAFETY: `GetForegroundWindow` has no preconditions.
    let fg = unsafe { GetForegroundWindow() };
    let mut ctx = Ctx {
        foreground: fg,
        windows: Vec::new(),
    };
    // SAFETY: `enum_win_proc` and `&mut ctx` remain valid for the synchronous call.
    if unsafe { EnumWindows(Some(enum_win_proc), (&mut ctx as *mut Ctx) as LPARAM) } == 0
        && ctx.windows.is_empty()
    {
        return Err(io::Error::last_os_error());
    }
    Ok(ctx.windows)
}

pub fn capture_region_bgra(rect: DesktopRect) -> io::Result<CapturedBgra> {
    if rect.width <= 0 || rect.height <= 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "capture region must have positive width and height",
        ));
    }
    // SAFETY: `GetDC(null_mut())` acquires the virtual screen DC, owned by `ScreenDc`.
    let screen_raw = unsafe { GetDC(null_mut()) };
    if screen_raw.is_null() {
        return Err(io::Error::last_os_error());
    }
    let screen = ScreenDc(screen_raw);

    // SAFETY: `CreateCompatibleDC` creates a memory DC compatible with `screen.0`.
    let mem_raw = unsafe { CreateCompatibleDC(screen.0) };
    if mem_raw.is_null() {
        return Err(io::Error::last_os_error());
    }
    let mem = MemoryDc(mem_raw);

    // SAFETY: `CreateCompatibleBitmap` creates a bitmap of size `width x height`.
    let bmp_raw = unsafe { CreateCompatibleBitmap(screen.0, rect.width, rect.height) };
    if bmp_raw.is_null() {
        return Err(io::Error::last_os_error());
    }
    let bmp = OwnedBitmap(bmp_raw);

    let old = unsafe { SelectObject(mem.0, bmp.0 as _) };
    let blt_ok = unsafe {
        BitBlt(
            mem.0,
            0,
            0,
            rect.width,
            rect.height,
            screen.0,
            rect.x,
            rect.y,
            SRCCOPY,
        )
    };
    if !old.is_null() {
        unsafe {
            SelectObject(mem.0, old);
        }
    }
    if blt_ok == 0 {
        return Err(io::Error::last_os_error());
    }

    let mut bmi: BITMAPINFO = unsafe { zeroed() };
    bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = rect.width;
    bmi.bmiHeader.biHeight = -rect.height; // top-down DIB
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;

    let byte_len = (rect.width as usize) * (rect.height as usize) * 4;
    let mut pixels_bgra = vec![0u8; byte_len];
    // SAFETY: `pixels_bgra` is sized for `width * height * 4` bytes matching `bmi`.
    let rows = unsafe {
        GetDIBits(
            mem.0,
            bmp.0,
            0,
            rect.height as u32,
            pixels_bgra.as_mut_ptr() as *mut _,
            &mut bmi,
            DIB_RGB_COLORS,
        )
    };
    if rows == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(CapturedBgra {
        width: rect.width as u32,
        height: rect.height as u32,
        rect,
        pixels_bgra,
    })
}

pub fn set_window_capture_excluded(hwnd: u64, excluded: bool) -> io::Result<()> {
    let affinity = if excluded { WDA_EXCLUDEFROMCAPTURE } else { 0 };
    // SAFETY: `SetWindowDisplayAffinity` accepts a valid window handle and `WDA_NONE` (0) or `WDA_EXCLUDEFROMCAPTURE`.
    let ok = unsafe { SetWindowDisplayAffinity(hwnd as usize as HWND, affinity) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub fn exclude_window_from_capture(hwnd: u64) -> io::Result<()> {
    set_window_capture_excluded(hwnd, true)
}

pub fn cursor_position() -> io::Result<(i32, i32)> {
    let mut pt = POINT { x: 0, y: 0 };
    // SAFETY: `pt` is a valid out pointer.
    if unsafe { GetCursorPos(&mut pt) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((pt.x, pt.y))
}

pub fn last_input_age_ms() -> Option<u32> {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: `info.cbSize` is initialized to `size_of::<LASTINPUTINFO>()`.
    if unsafe { GetLastInputInfo(&mut info) } == 0 {
        return None;
    }
    // SAFETY: `GetTickCount` has no preconditions.
    let now = unsafe { GetTickCount() };
    Some(now.wrapping_sub(info.dwTime))
}

pub fn is_escape_key_down() -> bool {
    // SAFETY: `GetAsyncKeyState` takes a virtual-key constant.
    (unsafe { GetAsyncKeyState(VK_ESCAPE as i32) } as u16 & 0x8000) != 0
}

/// Spawn a dedicated Win32 listener thread for:
/// - `Ctrl+Shift+Space` global floating command bar toggle (`RegisterHotKey` with `MOD_NOREPEAT`).
/// - `Ctrl+Alt+Space` global Push-to-Talk voice toggle (`RegisterHotKey` with `MOD_NOREPEAT`).
/// - Edge-triggered physical `Esc` emergency stop while `esc_active` is `true`.
///
/// Both hotkeys are automatically unregistered when `stop` is set to `true` and
/// the returned thread handle exits cleanly.
pub fn spawn_global_hotkey_listener(
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    esc_active: std::sync::Arc<std::sync::atomic::AtomicBool>,
    on_toggle_bar: impl Fn() + Send + 'static,
    on_ptt: impl Fn() + Send + 'static,
    on_emergency_esc: impl Fn() + Send + 'static,
) -> std::io::Result<std::thread::JoinHandle<()>> {
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, UnregisterHotKey, VK_SPACE,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{MSG, PM_REMOVE, PeekMessageW, WM_HOTKEY};

    const TOGGLE_HOTKEY_ID: i32 = 0x414C_5048; // "ALPH"
    const PTT_HOTKEY_ID: i32 = 0x414C_5054; // "ALPT"

    struct HotkeyGuard {
        toggle_ok: bool,
        ptt_ok: bool,
        toggle_id: i32,
        ptt_id: i32,
    }

    impl Drop for HotkeyGuard {
        fn drop(&mut self) {
            if self.toggle_ok {
                unsafe {
                    UnregisterHotKey(null_mut(), self.toggle_id);
                }
            }
            if self.ptt_ok {
                unsafe {
                    UnregisterHotKey(null_mut(), self.ptt_id);
                }
            }
            let _ = release_all_held_inputs();
        }
    }

    std::thread::Builder::new()
        .name("alpha-vision-hotkey".to_string())
        .spawn(move || {
            let toggle_ok = unsafe {
                RegisterHotKey(
                    null_mut(),
                    TOGGLE_HOTKEY_ID,
                    MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT,
                    VK_SPACE as u32,
                )
            } != 0;
            let ptt_ok = unsafe {
                RegisterHotKey(
                    null_mut(),
                    PTT_HOTKEY_ID,
                    MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                    VK_SPACE as u32,
                )
            } != 0;
            let _guard = HotkeyGuard {
                toggle_ok,
                ptt_ok,
                toggle_id: TOGGLE_HOTKEY_ID,
                ptt_id: PTT_HOTKEY_ID,
            };

            let mut prev_esc_down = false;
            let mut last_esc_press: Option<Instant> = None;
            let mut msg: MSG = unsafe { zeroed() };

            while !stop.load(Ordering::Relaxed) {
                while unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } != 0 {
                    if msg.message == WM_HOTKEY {
                        match msg.wParam as i32 {
                            TOGGLE_HOTKEY_ID => {
                                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(&on_toggle_bar));
                            }
                            PTT_HOTKEY_ID => {
                                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(&on_ptt));
                            }
                            _ => {}
                        }
                    }
                }

                if esc_active.load(Ordering::Relaxed) {
                    let down = is_escape_key_down();
                    if down && !prev_esc_down {
                        let now = Instant::now();
                        let is_double = last_esc_press
                            .map(|prev| now.duration_since(prev) <= Duration::from_millis(700))
                            .unwrap_or(false);
                        if is_double {
                            last_esc_press = None;
                            let _ = release_all_held_inputs();
                            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(&on_emergency_esc));
                        } else {
                            last_esc_press = Some(now);
                        }
                    }
                    prev_esc_down = down;
                } else {
                    prev_esc_down = false;
                    last_esc_press = None;
                }

                std::thread::sleep(Duration::from_millis(35));
            }
        })
}

pub fn focus_window(hwnd: u64) -> io::Result<()> {
    let raw = hwnd as usize as HWND;
    // SAFETY: `ShowWindow` and `SetForegroundWindow` safely validate `HWND`.
    unsafe {
        if IsIconic(raw) != 0 {
            ShowWindow(raw, SW_RESTORE);
        }
        if SetForegroundWindow(raw) == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

fn mouse_input(dx: i32, dy: i32, mouse_data: u32, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: mouse_data,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn key_input(vk: u16, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn normalize_virtual_screen_coords(x: i32, y: i32) -> (i32, i32) {
    let v = virtual_screen_rect();
    let nx = (((x - v.x) as f64) * 65535.0 / (v.width.max(1) as f64))
        .round()
        .clamp(0.0, 65535.0) as i32;
    let ny = (((y - v.y) as f64) * 65535.0 / (v.height.max(1) as f64))
        .round()
        .clamp(0.0, 65535.0) as i32;
    (nx, ny)
}

fn dispatch_inputs(inputs: &[INPUT]) -> io::Result<()> {
    if inputs.is_empty() {
        return Ok(());
    }
    // SAFETY: `inputs.as_ptr()` points to `inputs.len()` valid `INPUT` structs.
    let sent = unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) };
    if sent == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub fn send_mouse_move(x: i32, y: i32) -> io::Result<()> {
    let (nx, ny) = normalize_virtual_screen_coords(x, y);
    dispatch_inputs(&[mouse_input(
        nx,
        ny,
        0,
        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
    )])
}

pub fn send_mouse_click(x: i32, y: i32, button: u8, double: bool) -> io::Result<()> {
    let (nx, ny) = normalize_virtual_screen_coords(x, y);
    let (down_flag, up_flag) = match button {
        1 => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        2 => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        _ => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
    };
    let move_flags = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
    let mut seq = vec![
        mouse_input(nx, ny, 0, move_flags),
        mouse_input(nx, ny, 0, down_flag | move_flags),
        mouse_input(nx, ny, 0, up_flag | move_flags),
    ];
    if double {
        seq.push(mouse_input(nx, ny, 0, down_flag | move_flags));
        seq.push(mouse_input(nx, ny, 0, up_flag | move_flags));
    }
    dispatch_inputs(&seq)
}

pub fn send_mouse_drag(x1: i32, y1: i32, x2: i32, y2: i32, button: u8) -> io::Result<()> {
    let (nx1, ny1) = normalize_virtual_screen_coords(x1, y1);
    let (nx2, ny2) = normalize_virtual_screen_coords(x2, y2);
    let (down_flag, up_flag) = match button {
        1 => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        2 => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        _ => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
    };
    let move_flags = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
    dispatch_inputs(&[
        mouse_input(nx1, ny1, 0, move_flags),
        mouse_input(nx1, ny1, 0, down_flag | move_flags),
        mouse_input(nx2, ny2, 0, move_flags),
        mouse_input(nx2, ny2, 0, up_flag | move_flags),
    ])
}

pub fn send_mouse_scroll(dx: i32, dy: i32) -> io::Result<()> {
    let mut seq = Vec::new();
    if dy != 0 {
        seq.push(mouse_input(0, 0, (dy * 120) as u32, MOUSEEVENTF_WHEEL));
    }
    if dx != 0 {
        seq.push(mouse_input(0, 0, (dx * 120) as u32, MOUSEEVENTF_HWHEEL));
    }
    dispatch_inputs(&seq)
}

pub fn send_unicode_text(text: &str) -> io::Result<()> {
    let mut seq = Vec::with_capacity(text.len() * 2);
    for unit in text.encode_utf16() {
        seq.push(key_input(0, unit, KEYEVENTF_UNICODE));
        seq.push(key_input(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
    }
    dispatch_inputs(&seq)
}

pub fn send_key_combo(vk_codes: &[u16]) -> io::Result<()> {
    let mut seq = Vec::with_capacity(vk_codes.len() * 2);
    for &vk in vk_codes {
        seq.push(key_input(vk, 0, 0));
    }
    for &vk in vk_codes.iter().rev() {
        seq.push(key_input(vk, 0, KEYEVENTF_KEYUP));
    }
    dispatch_inputs(&seq)
}

/// Release any held modifier keys and mouse buttons on cancellation or takeover.
pub fn release_all_held_inputs() -> io::Result<()> {
    let mut seq = Vec::new();
    for vk in [
        VK_CONTROL,
        VK_SHIFT,
        VK_MENU,
        VK_LWIN,
        VK_RWIN,
    ] {
        // SAFETY: `GetAsyncKeyState` takes a valid virtual-key constant.
        if (unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000) != 0 {
            seq.push(key_input(vk, 0, KEYEVENTF_KEYUP));
        }
    }
    for (vk, up_flag) in [
        (VK_LBUTTON, MOUSEEVENTF_LEFTUP),
        (VK_RBUTTON, MOUSEEVENTF_RIGHTUP),
        (VK_MBUTTON, MOUSEEVENTF_MIDDLEUP),
    ] {
        // SAFETY: `GetAsyncKeyState` takes a valid virtual-key constant.
        if (unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000) != 0 {
            seq.push(mouse_input(0, 0, 0, up_flag));
        }
    }
    dispatch_inputs(&seq)
}
