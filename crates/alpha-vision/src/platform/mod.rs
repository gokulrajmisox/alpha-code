pub mod linux_wayland;
pub mod linux_x11;
pub mod macos;
pub mod mock;
pub mod windows;

use anyhow::Result;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x
            && py >= self.y
            && px < self.x.saturating_add(self.width)
            && py < self.y.saturating_add(self.height)
    }

    pub fn intersection(&self, other: &Rect) -> Option<Rect> {
        let x1 = self.x.max(other.x);
        let y1 = self.y.max(other.y);
        let x2 = self.x.saturating_add(self.width).min(other.x.saturating_add(other.width));
        let y2 = self.y.saturating_add(self.height).min(other.y.saturating_add(other.height));
        let w = x2 - x1;
        let h = y2 - y1;
        if w > 0 && h > 0 {
            Some(Rect { x: x1, y: y1, width: w, height: h })
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MonitorInfo {
    pub id: String,
    pub name: String,
    pub rect: Rect,
    pub work_area: Rect,
    pub is_primary: bool,
    pub scale_factor: f64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowInfo {
    pub id: u64,
    pub title: String,
    pub pid: u32,
    pub rect: Rect,
    pub is_visible: bool,
    pub is_minimized: bool,
    pub is_foreground: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformCapabilities {
    pub os: String,
    pub display_server: String,
    pub screen_capture: bool,
    pub window_capture: bool,
    pub multi_monitor: bool,
    pub roi_capture: bool,
    pub hud_exclusion: bool,
    pub mouse_control: bool,
    pub keyboard_control: bool,
    pub window_focus: bool,
    pub physical_input_detection: bool,
    pub unsupported_reasons: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureTarget {
    PrimaryMonitor,
    VirtualDesktop,
    Monitor(String),
    Window(u64),
    ActiveWindow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

impl MouseButton {
    pub fn to_code(self) -> u8 {
        match self {
            Self::Left => 0,
            Self::Right => 1,
            Self::Middle => 2,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DesktopAction {
    MoveMouse {
        x: i32,
        y: i32,
    },
    Click {
        x: i32,
        y: i32,
        button: MouseButton,
        double: bool,
    },
    Drag {
        from_x: i32,
        from_y: i32,
        to_x: i32,
        to_y: i32,
        button: MouseButton,
    },
    Scroll {
        dx: i32,
        dy: i32,
    },
    TypeText {
        text: String,
    },
    KeyCombo {
        keys: Vec<String>,
    },
    FocusWindow {
        window_id: u64,
    },
    SwitchApp {
        title_contains: String,
    },
    Wait {
        ms: u64,
    },
}

impl DesktopAction {
    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::MoveMouse { .. } => "move_mouse",
            Self::Click { .. } => "click",
            Self::Drag { .. } => "drag",
            Self::Scroll { .. } => "scroll",
            Self::TypeText { .. } => "type_text",
            Self::KeyCombo { .. } => "key_combo",
            Self::FocusWindow { .. } => "focus_window",
            Self::SwitchApp { .. } => "switch_app",
            Self::Wait { .. } => "wait",
        }
    }

    pub fn coordinates(&self) -> Option<(i32, i32)> {
        match self {
            Self::MoveMouse { x, y } | Self::Click { x, y, .. } => Some((*x, *y)),
            Self::Drag { from_x, from_y, .. } => Some((*from_x, *from_y)),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct RawFrame {
    pub width: u32,
    pub height: u32,
    pub rect: Rect,
    /// Pixel format: BGRA8
    pub pixels_bgra: Vec<u8>,
    pub monitor_id: Option<String>,
    pub hud_excluded: bool,
}

pub trait DesktopBackend: Send + Sync {
    fn capabilities(&self) -> PlatformCapabilities;
    fn list_monitors(&self) -> Result<Vec<MonitorInfo>>;
    fn list_windows(&self) -> Result<Vec<WindowInfo>>;
    fn foreground_window(&self) -> Option<WindowInfo>;
    fn capture_raw(
        &self,
        target: &CaptureTarget,
        roi: Option<Rect>,
        exclude_hud: bool,
    ) -> Result<RawFrame>;
    fn execute_action(&self, action: &DesktopAction) -> Result<()>;
    fn release_all_inputs(&self) -> Result<()>;
    fn cursor_position(&self) -> Result<(i32, i32)>;
    fn is_escape_pressed(&self) -> bool;
    fn last_physical_input_age_ms(&self) -> Option<u32>;
}

pub fn create_native_backend() -> Box<dyn DesktopBackend> {
    #[cfg(target_os = "windows")]
    {
        Box::new(windows::WindowsDesktopBackend::new())
    }
    #[cfg(target_os = "macos")]
    {
        Box::new(macos::MacOsDesktopBackend::new())
    }
    #[cfg(target_os = "linux")]
    {
        if linux_wayland::is_wayland_session() {
            Box::new(linux_wayland::LinuxWaylandBackend::new())
        } else {
            Box::new(linux_x11::LinuxX11Backend::new())
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        Box::new(linux_x11::LinuxX11Backend::new())
    }
}
