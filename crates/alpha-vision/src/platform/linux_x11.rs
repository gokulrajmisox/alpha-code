use super::{
    CaptureTarget, DesktopAction, DesktopBackend, MonitorInfo, PlatformCapabilities, RawFrame,
    Rect, WindowInfo,
};
use anyhow::{Result, bail};

pub struct LinuxX11Backend;

impl LinuxX11Backend {
    pub fn new() -> Self {
        Self
    }
}

impl Default for LinuxX11Backend {
    fn default() -> Self {
        Self::new()
    }
}

pub fn linux_x11_capabilities(has_display: bool) -> PlatformCapabilities {
    let mut unsupported_reasons = Vec::new();
    if !has_display {
        unsupported_reasons.push("DISPLAY is not set; X11 display server is unavailable".to_string());
    }
    PlatformCapabilities {
        os: "linux".to_string(),
        display_server: "x11".to_string(),
        screen_capture: has_display,
        window_capture: has_display,
        multi_monitor: has_display,
        roi_capture: has_display,
        hud_exclusion: has_display,
        mouse_control: has_display,
        keyboard_control: has_display,
        window_focus: has_display,
        physical_input_detection: has_display,
        unsupported_reasons,
    }
}

impl DesktopBackend for LinuxX11Backend {
    fn capabilities(&self) -> PlatformCapabilities {
        let has_display = alpha_env::var("DISPLAY").is_ok_and(|v| !v.trim().is_empty());
        linux_x11_capabilities(has_display)
    }

    fn list_monitors(&self) -> Result<Vec<MonitorInfo>> {
        bail!("Linux X11 monitor enumeration requires a live X11 DISPLAY adapter on Linux")
    }

    fn list_windows(&self) -> Result<Vec<WindowInfo>> {
        bail!("Linux X11 window enumeration requires a live X11 DISPLAY adapter on Linux")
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
        bail!("Linux X11 capture requires an active X11 DISPLAY session")
    }

    fn execute_action(&self, _action: &DesktopAction) -> Result<()> {
        bail!("Linux X11 input injection requires an active X11 DISPLAY session")
    }

    fn release_all_inputs(&self) -> Result<()> {
        Ok(())
    }

    fn cursor_position(&self) -> Result<(i32, i32)> {
        bail!("Linux X11 cursor query requires an active X11 DISPLAY session")
    }

    fn is_escape_pressed(&self) -> bool {
        false
    }

    fn last_physical_input_age_ms(&self) -> Option<u32> {
        None
    }
}
