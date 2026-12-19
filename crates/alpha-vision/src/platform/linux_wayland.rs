use super::{
    CaptureTarget, DesktopAction, DesktopBackend, MonitorInfo, PlatformCapabilities, RawFrame,
    Rect, WindowInfo,
};
use anyhow::{Result, bail};

pub struct LinuxWaylandBackend;

impl LinuxWaylandBackend {
    pub fn new() -> Self {
        Self
    }
}

impl Default for LinuxWaylandBackend {
    fn default() -> Self {
        Self::new()
    }
}

pub fn is_wayland_session() -> bool {
    alpha_env::var("WAYLAND_DISPLAY").is_ok_and(|v| !v.trim().is_empty())
        || alpha_env::var("XDG_SESSION_TYPE")
            .is_ok_and(|v| v.trim().eq_ignore_ascii_case("wayland"))
}

pub fn linux_wayland_capabilities(has_wayland: bool) -> PlatformCapabilities {
    let mut unsupported_reasons = vec![
        "Wayland protocol sandboxing restricts arbitrary synthetic mouse/keyboard injection without compositor-specific portals"
            .to_string(),
        "Global window enumeration and arbitrary HUD exclusion depend on compositor protocols"
            .to_string(),
    ];
    if !has_wayland {
        unsupported_reasons.push("WAYLAND_DISPLAY is not set".to_string());
    }
    PlatformCapabilities {
        os: "linux".to_string(),
        display_server: "wayland".to_string(),
        screen_capture: has_wayland,
        window_capture: has_wayland,
        multi_monitor: has_wayland,
        roi_capture: has_wayland,
        hud_exclusion: false,
        mouse_control: false,
        keyboard_control: false,
        window_focus: false,
        physical_input_detection: false,
        unsupported_reasons,
    }
}

impl DesktopBackend for LinuxWaylandBackend {
    fn capabilities(&self) -> PlatformCapabilities {
        linux_wayland_capabilities(is_wayland_session())
    }

    fn list_monitors(&self) -> Result<Vec<MonitorInfo>> {
        bail!("Wayland monitor enumeration requires an active xdg-desktop-portal ScreenCast session")
    }

    fn list_windows(&self) -> Result<Vec<WindowInfo>> {
        bail!("Wayland does not expose global window lists to unprivileged clients")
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
        bail!("Wayland capture requires an active PipeWire / xdg-desktop-portal ScreenCast session")
    }

    fn execute_action(&self, action: &DesktopAction) -> Result<()> {
        bail!(
            "Unsupported on Wayland: `{}` requires compositor RemoteDesktop portal authorization",
            action.kind_name()
        )
    }

    fn release_all_inputs(&self) -> Result<()> {
        Ok(())
    }

    fn cursor_position(&self) -> Result<(i32, i32)> {
        bail!("Wayland does not expose global cursor coordinates to unprivileged clients")
    }

    fn is_escape_pressed(&self) -> bool {
        false
    }

    fn last_physical_input_age_ms(&self) -> Option<u32> {
        None
    }
}
