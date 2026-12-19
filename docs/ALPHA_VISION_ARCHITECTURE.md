# ALPHA VISION — Embedded Desktop Architecture

This document describes the embedded ALPHA VISION runtime integrated directly into `desktop/src-tauri`, eliminating competing Python or Electron automation engines while keeping `#![forbid(unsafe_code)]` across application crates.

---

## 1. Crate & Layer Architecture

```
React 19 UI (Desktop / VisionPage.tsx + FloatingCommandBar.tsx)
   │  Typed Tauri IPC (`desktop/src/lib/ipc.ts`) + Tauri events
   ▼
desktop/src-tauri/src/vision_bridge.rs  (#![forbid(unsafe_code)])
   │  Single `Arc<AlphaVisionRuntime>` inside `AppState`
   │  Secondary `WebviewWindow` (`command-bar`, `index.html#command-bar`)
   ▼
crates/alpha-vision  (#![forbid(unsafe_code)])
   ├── capture.rs       — CaptureManager + ChangeGatedCaptureState + privacy masking
   ├── computer_use.rs  — VisionExecutionMode (Guide / DryRun / Act / Background),
   │                      DesktopPlan builder, risk classifier, OPAV engine
   ├── safety.rs        — SafetyController, DesktopSessionLease, PhysicalConfirmationGate,
   │                      physical takeover pause, double-Esc stop, bounded audit log
   ├── perception.rs    — AutoOcrEngine (PaddleOCR / Tesseract fallback),
   │                      PlatformAccessibilityInspector (Windows UIA-first), FrameHistoryRing
   └── platform/        — DesktopBackend trait (Windows / X11 / Wayland / macOS / Mock)
   ▼
crates/alpha-sys/src/windows_desktop.rs  (Sole Win32 unsafe FFI boundary)
   ├── EnumDisplayMonitors / GetDpiForMonitor (multi-monitor + DPI scale)
   ├── BitBlt / GetDIBits (RAII GDI handles)
   ├── SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)
   ├── RegisterHotKey (Ctrl+Shift+Space, MOD_NOREPEAT) + PeekMessageW listener thread
   ├── Edge-triggered GetAsyncKeyState(VK_ESCAPE) while automation active
   └── SendInput + release_all_held_inputs()
```

---

## 2. IPC Commands & Events

| Command | Responsibility |
|---|---|
| `vision_list_monitors` | Enumerates connected displays, virtual screen rects, primary flag, and DPI `scale_factor`. |
| `vision_capture_gated` | Runs `observe_gated()` and returns a base64 PNG/JPEG `data_url` only when frame content fingerprint changed (or `force: true`). |
| `vision_embedded_status` | Returns live `VisionRuntimeStatus` from the embedded `Arc<AlphaVisionRuntime>` (no sidecar timeout). |
| `vision_run_mode` | Runs `guide`, `dry_run`, `act`, or `background` via `ObservePlanActVerifyEngine::run_mode_task`. |
| `vision_approve_plan` | Consumes a stored `DryRun` plan by `task_id` and executes it through `Act` + `SafetyController`. |
| `vision_take_control` | Immediately pauses automation, releases held inputs, clears `esc_active`, and records an audit entry. |
| `vision_embedded_action` | Handles `pause`, `resume`, `stop` / `emergency_stop`, `reset`, and `deny`. |
| `vision_embedded_confirm` | Human confirmation endpoint backed by `PhysicalConfirmationGate` (never forged by agents/MCP). |
| `vision_embedded_set_profile` | Switches `read_only`, `approval_required`, or `trusted`. |
| `toggle_command_bar` | Shows/hides the borderless always-on-top `command-bar` `WebviewWindow` with capture exclusion. |
| `get_command_bar_position` / `set_command_bar_position` | Persists floating command bar coordinates in `<ALPHA_HOME>/desktop-command-bar.json`. |

Events emitted to the UI:
- `alpha://vision-event` (`mode_started`, `mode_finished`, `plan_approved`, `take_control`, `state_changed`, `confirmation_approved`, `confirmation_denied`, `emergency_stop`).
- `alpha://command-bar-toggled` (`{ visible: boolean }`).
- `alpha://open-route` (`{ route: "vision" }`) when expanding from the native floating command bar to the main window.

---

## 3. Global Hotkey & Shutdown Lifecycle

- On startup (`.setup()` in `desktop/src-tauri/src/lib.rs`), `vision_bridge::start_global_hotkey_thread` spawns a dedicated `alpha-vision-hotkey` OS thread calling `RegisterHotKey(null, TOGGLE_HOTKEY_ID, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, VK_SPACE)`.
- Physical `Esc` polling (`GetAsyncKeyState(VK_ESCAPE)`) runs **only** while `esc_active` is `true` (active `Act` mode execution), preventing ordinary `Esc` usage in other apps from triggering stops.
- On `RunEvent::Exit`, `hotkey_stop` is set to `true`, `esc_active` is cleared, the thread exits its loop and calls `UnregisterHotKey`.

---

## 4. Model Provider Discovery

`desktop/src-tauri/src/provider_registry.rs` exposes `discover_provider_models(provider_id)` which queries live endpoints (`router.huggingface.co/v1/models`, OpenAI-compatible `/v1/models`, Ollama `/api/tags`) and parses `context_length`, `architecture.input_modalities` (vision), `providers[].supports_tools`, `pricing`, and `providers[].provider` without fabricating model IDs.
