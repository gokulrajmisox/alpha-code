use super::{
    CaptureTarget, DesktopAction, DesktopBackend, MonitorInfo, PlatformCapabilities, RawFrame,
    Rect, WindowInfo,
};
use anyhow::{Result, bail};

pub struct MacOsDesktopBackend;

impl MacOsDesktopBackend {
    pub fn new() -> Self {
        Self
    }
}

impl Default for MacOsDesktopBackend {
    fn default() -> Self {
        Self::new()
    }
}

pub fn macos_capabilities(running_on_macos: bool) -> PlatformCapabilities {
    let mut unsupported_reasons = Vec::new();
    if !running_on_macos {
        unsupported_reasons.push("macOS CoreGraphics backend is unavailable on this host OS".to_string());
    }
    PlatformCapabilities {
        os: "macos".to_string(),
        display_server: "quartz-coregraphics".to_string(),
        screen_capture: running_on_macos,
        window_capture: running_on_macos,
        multi_monitor: running_on_macos,
        roi_capture: running_on_macos,
        hud_exclusion: running_on_macos,
        mouse_control: running_on_macos,
        keyboard_control: running_on_macos,
        window_focus: running_on_macos,
        physical_input_detection: running_on_macos,
        unsupported_reasons,
    }
}

impl DesktopBackend for MacOsDesktopBackend {
    fn capabilities(&self) -> PlatformCapabilities {
        macos_capabilities(cfg!(target_os = "macos"))
    }

    fn list_monitors(&self) -> Result<Vec<MonitorInfo>> {
        bail!("macOS monitor enumeration requires CoreGraphics on macOS")
    }

    fn list_windows(&self) -> Result<Vec<WindowInfo>> {
        bail!("macOS window enumeration requires CoreGraphics on macOS")
    }

    fn foreground_window(&self) -> Option<WindowInfo> {
        None
    }

    fn capture_raw(
        &self,
        _target: &CaptureTarget,
        _roi: Option<Rect>,
        _exclude_hud: bool,
    ) -> Result<RawFrame> {
        bail!("macOS capture requires Screen Recording permission on macOS")
    }

    fn execute_action(&self, _action: &DesktopAction) -> Result<()> {
        bail!("macOS input injection requires Accessibility permission on macOS")
    }

    fn release_all_inputs(&self) -> Result<()> {
        Ok(())
    }

    fn cursor_position(&self) -> Result<(i32, i32)> {
        bail!("macOS cursor query requires CoreGraphics on macOS")
    }

    fn is_escape_pressed(&self) -> bool {
        false
    }

    fn last_physical_input_age_ms(&self) -> Option<u32> {
        None
    }
}
