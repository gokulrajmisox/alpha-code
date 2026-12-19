use super::{
    CaptureTarget, DesktopAction, DesktopBackend, MonitorInfo, PlatformCapabilities, RawFrame,
    Rect, WindowInfo,
};
#[cfg(not(target_os = "windows"))]
use anyhow::bail;
use anyhow::Result;

pub struct WindowsDesktopBackend;

impl WindowsDesktopBackend {
    pub fn new() -> Self {
        Self
    }
}

impl Default for WindowsDesktopBackend {
    fn default() -> Self {
        Self::new()
    }
}

pub fn windows_capabilities() -> PlatformCapabilities {
    PlatformCapabilities {
        os: "windows".to_string(),
        display_server: "win32-gdi-dwm".to_string(),
        screen_capture: true,
        window_capture: true,
        multi_monitor: true,
        roi_capture: true,
        hud_exclusion: true,
        mouse_control: true,
        keyboard_control: true,
        window_focus: true,
        physical_input_detection: true,
        unsupported_reasons: Vec::new(),
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use super::*;
    use alpha_sys::windows::desktop as win;

    pub fn from_win_rect(r: win::DesktopRect) -> Rect {
        Rect {
            x: r.x,
            y: r.y,
            width: r.width,
            height: r.height,
        }
    }

    pub fn to_win_rect(r: Rect) -> win::DesktopRect {
        win::DesktopRect {
            x: r.x,
            y: r.y,
            width: r.width,
            height: r.height,
        }
    }

    pub fn map_vk(key: &str) -> Option<u16> {
        match key.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "control" => Some(0x11),
            "alt" | "menu" => Some(0x12),
            "shift" => Some(0x10),
            "win" | "super" | "meta" => Some(0x5B),
            "enter" | "return" => Some(0x0D),
            "esc" | "escape" => Some(0x1B),
            "tab" => Some(0x09),
            "space" => Some(0x20),
            "backspace" => Some(0x08),
            "delete" | "del" => Some(0x2E),
            "up" => Some(0x26),
            "down" => Some(0x28),
            "left" => Some(0x25),
            "right" => Some(0x27),
            "home" => Some(0x24),
            "end" => Some(0x23),
            "pageup" => Some(0x21),
            "pagedown" => Some(0x22),
            "f1" => Some(0x70),
            "f2" => Some(0x71),
            "f3" => Some(0x72),
            "f4" => Some(0x73),
            "f5" => Some(0x74),
            "f6" => Some(0x75),
            "f7" => Some(0x76),
            "f8" => Some(0x77),
            "f9" => Some(0x78),
            "f10" => Some(0x79),
            "f11" => Some(0x7A),
            "f12" => Some(0x7B),
            s if s.len() == 1 => {
                let b = s.as_bytes()[0].to_ascii_uppercase();
                if b.is_ascii_alphanumeric() {
                    Some(b as u16)
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

impl DesktopBackend for WindowsDesktopBackend {
    fn capabilities(&self) -> PlatformCapabilities {
        windows_capabilities()
    }

    fn list_monitors(&self) -> Result<Vec<MonitorInfo>> {
        #[cfg(target_os = "windows")]
        {
            let mons = alpha_sys::windows::desktop::enumerate_monitors()?;
            Ok(mons
                .into_iter()
                .map(|m| MonitorInfo {
                    id: m.id,
                    name: m.name,
                    rect: imp::from_win_rect(m.rect),
                    work_area: imp::from_win_rect(m.work_area),
                    is_primary: m.is_primary,
                    scale_factor: m.scale_factor,
                })
                .collect())
        }
        #[cfg(not(target_os = "windows"))]
        {
            bail!("WindowsDesktopBackend is only available on Windows")
        }
    }

    fn list_windows(&self) -> Result<Vec<WindowInfo>> {
        #[cfg(target_os = "windows")]
        {
            let wins = alpha_sys::windows::desktop::enumerate_windows()?;
            Ok(wins
                .into_iter()
                .map(|w| WindowInfo {
                    id: w.id,
                    title: w.title,
                    pid: w.pid,
                    rect: imp::from_win_rect(w.rect),
                    is_visible: w.is_visible,
                    is_minimized: w.is_minimized,
                    is_foreground: w.is_foreground,
                })
                .collect())
        }
        #[cfg(not(target_os = "windows"))]
        {
            bail!("WindowsDesktopBackend is only available on Windows")
        }
    }

    fn foreground_window(&self) -> Option<WindowInfo> {
        #[cfg(target_os = "windows")]
        {
            alpha_sys::windows::desktop::foreground_window().map(|w| WindowInfo {
                id: w.id,
                title: w.title,
                pid: w.pid,
                rect: imp::from_win_rect(w.rect),
                is_visible: w.is_visible,
                is_minimized: w.is_minimized,
                is_foreground: w.is_foreground,
            })
        }
        #[cfg(not(target_os = "windows"))]
        {
            None
        }
    }

    fn capture_raw(
        &self,
        target: &CaptureTarget,
        roi: Option<Rect>,
        exclude_hud: bool,
    ) -> Result<RawFrame> {
        #[cfg(target_os = "windows")]
        {
            use alpha_sys::windows::desktop as win;
            let monitors = self.list_monitors()?;
            let (mut base_rect, monitor_id) = match target {
                CaptureTarget::VirtualDesktop => (imp::from_win_rect(win::virtual_screen_rect()), None),
                CaptureTarget::PrimaryMonitor => {
                    if let Some(m) = monitors.iter().find(|m| m.is_primary).or_else(|| monitors.first()) {
                        (m.rect, Some(m.id.clone()))
                    } else {
                        (imp::from_win_rect(win::virtual_screen_rect()), None)
                    }
                }
                CaptureTarget::Monitor(id) => {
                    let m = monitors
                        .iter()
                        .find(|m| &m.id == id || m.name == *id)
                        .ok_or_else(|| anyhow::anyhow!("monitor `{id}` not found"))?;
                    (m.rect, Some(m.id.clone()))
                }
                CaptureTarget::Window(hwnd) => {
                    let w = self
                        .list_windows()?
                        .into_iter()
                        .find(|w| w.id == *hwnd)
                        .ok_or_else(|| anyhow::anyhow!("window `{hwnd}` not found"))?;
                    (w.rect, None)
                }
                CaptureTarget::ActiveWindow => {
                    let w = self
                        .foreground_window()
                        .ok_or_else(|| anyhow::anyhow!("no active foreground window"))?;
                    (w.rect, None)
                }
            };
            if let Some(roi_rect) = roi {
                base_rect = base_rect
                    .intersection(&roi_rect)
                    .ok_or_else(|| anyhow::anyhow!("ROI does not intersect capture target"))?;
            }
            let cap = win::capture_region_bgra(imp::to_win_rect(base_rect))?;
            Ok(RawFrame {
                width: cap.width,
                height: cap.height,
                rect: imp::from_win_rect(cap.rect),
                pixels_bgra: cap.pixels_bgra,
                monitor_id,
                hud_excluded: exclude_hud,
            })
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (target, roi, exclude_hud);
            bail!("WindowsDesktopBackend is only available on Windows")
        }
    }

    fn execute_action(&self, action: &DesktopAction) -> Result<()> {
        #[cfg(target_os = "windows")]
        {
            use alpha_sys::windows::desktop as win;
            match action {
                DesktopAction::MoveMouse { x, y } => win::send_mouse_move(*x, *y)?,
                DesktopAction::Click {
                    x,
                    y,
                    button,
                    double,
                } => win::send_mouse_click(*x, *y, button.to_code(), *double)?,
                DesktopAction::Drag {
                    from_x,
                    from_y,
                    to_x,
                    to_y,
                    button,
                } => win::send_mouse_drag(*from_x, *from_y, *to_x, *to_y, button.to_code())?,
                DesktopAction::Scroll { dx, dy } => win::send_mouse_scroll(*dx, *dy)?,
                DesktopAction::TypeText { text } => win::send_unicode_text(text)?,
                DesktopAction::KeyCombo { keys } => {
                    let mut vks = Vec::with_capacity(keys.len());
                    for k in keys {
                        let vk = imp::map_vk(k)
                            .ok_or_else(|| anyhow::anyhow!("unsupported key `{k}`"))?;
                        vks.push(vk);
                    }
                    win::send_key_combo(&vks)?;
                }
                DesktopAction::FocusWindow { window_id } => win::focus_window(*window_id)?,
                DesktopAction::SwitchApp { title_contains } => {
                    let needle = title_contains.to_ascii_lowercase();
                    let target = self
                        .list_windows()?
                        .into_iter()
                        .find(|w| w.title.to_ascii_lowercase().contains(&needle))
                        .ok_or_else(|| anyhow::anyhow!("no window matching `{title_contains}`"))?;
                    win::focus_window(target.id)?;
                }
                DesktopAction::Wait { ms } => {
                    std::thread::sleep(std::time::Duration::from_millis((*ms).min(10_000)));
                }
            }
            Ok(())
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = action;
            bail!("WindowsDesktopBackend is only available on Windows")
        }
    }

    fn release_all_inputs(&self) -> Result<()> {
        #[cfg(target_os = "windows")]
        {
            alpha_sys::windows::desktop::release_all_held_inputs()?;
            Ok(())
        }
        #[cfg(not(target_os = "windows"))]
        {
            Ok(())
        }
    }

    fn cursor_position(&self) -> Result<(i32, i32)> {
        #[cfg(target_os = "windows")]
        {
            Ok(alpha_sys::windows::desktop::cursor_position()?)
        }
        #[cfg(not(target_os = "windows"))]
        {
            bail!("WindowsDesktopBackend is only available on Windows")
        }
    }

    fn is_escape_pressed(&self) -> bool {
        #[cfg(target_os = "windows")]
        {
            alpha_sys::windows::desktop::is_escape_key_down()
        }
        #[cfg(not(target_os = "windows"))]
        {
            false
        }
    }

    fn last_physical_input_age_ms(&self) -> Option<u32> {
        #[cfg(target_os = "windows")]
        {
            alpha_sys::windows::desktop::last_input_age_ms()
        }
        #[cfg(not(target_os = "windows"))]
        {
            None
        }
    }
}
