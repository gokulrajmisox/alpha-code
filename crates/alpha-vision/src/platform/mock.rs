use super::{
    CaptureTarget, DesktopAction, DesktopBackend, MonitorInfo, PlatformCapabilities, RawFrame,
    Rect, WindowInfo,
};
use anyhow::Result;
use std::sync::Mutex;

/// Deterministic in-memory desktop backend for unit, safety, MCP, and workflow tests.
pub struct MockDesktopBackend {
    state: Mutex<MockState>,
}

struct MockState {
    monitors: Vec<MonitorInfo>,
    windows: Vec<WindowInfo>,
    cursor: (i32, i32),
    escape_pressed: bool,
    last_physical_input_age_ms: Option<u32>,
    recorded_actions: Vec<DesktopAction>,
    released_inputs_count: u32,
}

impl Default for MockDesktopBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl MockDesktopBackend {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(MockState {
                monitors: vec![
                    MonitorInfo {
                        id: "monitor-0".to_string(),
                        name: "Primary 1080p".to_string(),
                        rect: Rect {
                            x: 0,
                            y: 0,
                            width: 1920,
                            height: 1080,
                        },
                        work_area: Rect {
                            x: 0,
                            y: 0,
                            width: 1920,
                            height: 1040,
                        },
                        is_primary: true,
                        scale_factor: 1.0,
                    },
                    MonitorInfo {
                        id: "monitor-1".to_string(),
                        name: "Secondary 1080p".to_string(),
                        rect: Rect {
                            x: 1920,
                            y: 0,
                            width: 1920,
                            height: 1080,
                        },
                        work_area: Rect {
                            x: 1920,
                            y: 0,
                            width: 1920,
                            height: 1040,
                        },
                        is_primary: false,
                        scale_factor: 1.0,
                    },
                ],
                windows: vec![
                    WindowInfo {
                        id: 101,
                        title: "Local App - Chromium".to_string(),
                        pid: 4242,
                        rect: Rect {
                            x: 40,
                            y: 40,
                            width: 1280,
                            height: 800,
                        },
                        is_visible: true,
                        is_minimized: false,
                        is_foreground: true,
                    },
                    WindowInfo {
                        id: 202,
                        title: "1Password".to_string(),
                        pid: 5150,
                        rect: Rect {
                            x: 1360,
                            y: 80,
                            width: 420,
                            height: 520,
                        },
                        is_visible: true,
                        is_minimized: false,
                        is_foreground: false,
                    },
                ],
                cursor: (320, 240),
                escape_pressed: false,
                last_physical_input_age_ms: Some(5_000),
                recorded_actions: Vec::new(),
                released_inputs_count: 0,
            }),
        }
    }

    pub fn simulate_physical_mouse_move(&self, x: i32, y: i32) {
        let mut s = self.state.lock().unwrap();
        s.cursor = (x, y);
        s.last_physical_input_age_ms = Some(5);
    }

    pub fn simulate_escape_pressed(&self, pressed: bool) {
        let mut s = self.state.lock().unwrap();
        s.escape_pressed = pressed;
    }

    pub fn move_foreground_window(&self, new_rect: Rect) {
        let mut s = self.state.lock().unwrap();
        if let Some(w) = s.windows.iter_mut().find(|w| w.is_foreground) {
            w.rect = new_rect;
        }
    }

    pub fn focus_sensitive_window(&self, window_id: u64) {
        let mut s = self.state.lock().unwrap();
        for w in &mut s.windows {
            w.is_foreground = w.id == window_id;
        }
    }

    pub fn recorded_actions(&self) -> Vec<DesktopAction> {
        self.state.lock().unwrap().recorded_actions.clone()
    }

    pub fn released_inputs_count(&self) -> u32 {
        self.state.lock().unwrap().released_inputs_count
    }
}

impl DesktopBackend for MockDesktopBackend {
    fn capabilities(&self) -> PlatformCapabilities {
        PlatformCapabilities {
            os: "mock".to_string(),
            display_server: "mock-virtual".to_string(),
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

    fn list_monitors(&self) -> Result<Vec<MonitorInfo>> {
        Ok(self.state.lock().unwrap().monitors.clone())
    }

    fn list_windows(&self) -> Result<Vec<WindowInfo>> {
        Ok(self.state.lock().unwrap().windows.clone())
    }

    fn foreground_window(&self) -> Option<WindowInfo> {
        self.state
            .lock()
            .unwrap()
            .windows
            .iter()
            .find(|w| w.is_foreground)
            .cloned()
    }

    fn capture_raw(
        &self,
        target: &CaptureTarget,
        roi: Option<Rect>,
        exclude_hud: bool,
    ) -> Result<RawFrame> {
        let s = self.state.lock().unwrap();
        let (mut rect, mon_id) = match target {
            CaptureTarget::PrimaryMonitor => (s.monitors[0].rect, Some(s.monitors[0].id.clone())),
            CaptureTarget::VirtualDesktop => (
                Rect {
                    x: 0,
                    y: 0,
                    width: 3840,
                    height: 1080,
                },
                None,
            ),
            CaptureTarget::Monitor(id) => {
                let m = s
                    .monitors
                    .iter()
                    .find(|m| &m.id == id)
                    .ok_or_else(|| anyhow::anyhow!("monitor `{id}` not found"))?;
                (m.rect, Some(m.id.clone()))
            }
            CaptureTarget::Window(id) => {
                let w = s
                    .windows
                    .iter()
                    .find(|w| w.id == *id)
                    .ok_or_else(|| anyhow::anyhow!("window `{id}` not found"))?;
                (w.rect, None)
            }
            CaptureTarget::ActiveWindow => {
                let w = s
                    .windows
                    .iter()
                    .find(|w| w.is_foreground)
                    .ok_or_else(|| anyhow::anyhow!("no foreground window"))?;
                (w.rect, None)
            }
        };
        if let Some(r) = roi {
            rect = rect
                .intersection(&r)
                .ok_or_else(|| anyhow::anyhow!("ROI does not intersect capture target"))?;
        }
        // Keep test frames lightweight (clamped synthetic raster dimensions up to 320x180)
        // while preserving logical rect metadata.
        let rw = (rect.width.max(1) as u32).min(320);
        let rh = (rect.height.max(1) as u32).min(180);
        let mut pixels = vec![0u8; (rw * rh * 4) as usize];
        for (idx, chunk) in pixels.chunks_exact_mut(4).enumerate() {
            chunk[0] = ((idx % 251) as u8).wrapping_add(16); // B
            chunk[1] = 24; // G
            chunk[2] = 18; // R
            chunk[3] = 255; // A
        }
        Ok(RawFrame {
            width: rw,
            height: rh,
            rect,
            pixels_bgra: pixels,
            monitor_id: mon_id,
            hud_excluded: exclude_hud,
        })
    }

    fn execute_action(&self, action: &DesktopAction) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        match action {
            DesktopAction::MoveMouse { x, y } | DesktopAction::Click { x, y, .. } => {
                s.cursor = (*x, *y);
            }
            DesktopAction::Drag { to_x, to_y, .. } => {
                s.cursor = (*to_x, *to_y);
            }
            DesktopAction::FocusWindow { window_id } => {
                for w in &mut s.windows {
                    w.is_foreground = w.id == *window_id;
                }
            }
            DesktopAction::SwitchApp { title_contains } => {
                let needle = title_contains.to_ascii_lowercase();
                if let Some(id) = s
                    .windows
                    .iter()
                    .find(|w| w.title.to_ascii_lowercase().contains(&needle))
                    .map(|w| w.id)
                {
                    for w in &mut s.windows {
                        w.is_foreground = w.id == id;
                    }
                }
            }
            _ => {}
        }
        s.recorded_actions.push(action.clone());
        Ok(())
    }

    fn release_all_inputs(&self) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        s.released_inputs_count += 1;
        Ok(())
    }

    fn cursor_position(&self) -> Result<(i32, i32)> {
        Ok(self.state.lock().unwrap().cursor)
    }

    fn is_escape_pressed(&self) -> bool {
        self.state.lock().unwrap().escape_pressed
    }

    fn last_physical_input_age_ms(&self) -> Option<u32> {
        self.state.lock().unwrap().last_physical_input_age_ms
    }
}
