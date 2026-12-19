# ALPHA VISION — Architecture, Audit & License Compliance

## 1. Pre-Implementation Codebase Audit

### 1.1 ALPHA CODE Workspace Mapping
- **`crates/alpha-sys`**: Sole home for `unsafe` OS FFI wrappers (`#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]`), enforced by CI's `unsafe-outside-alpha-sys` ratchet.
- **`crates/alpha-app-core/src/tool/`**: Existing `Tool` trait and `Registry`; includes a macOS-only `computer` tool (`#[cfg(target_os = "macos")]`) and `browser` tool. Cross-platform desktop perception, safety state machine, and MCP server did not exist.
- **`crates/alpha-base/src/mcp/`**: Existing MCP client (`protocol.rs`, `manager.rs`, `client.rs`) supporting JSON-RPC 2.0 stdio and HTTP servers.
- **`crates/alpha-voice`**: Client-side microphone capture (`cpal` optional) and dictation/STT integration.
- **`crates/alpha-swarm-core` & `crates/alpha-plan`**: Multi-agent roles (`AgentRoleKind`), capabilities, `AdaptiveScheduler`, `VersionedPlan` DAGs, and independent 5-role `quality.rs` verification.
- **`crates/alpha-config-types` & `crates/alpha-base/src/config.rs`**: Typed `Config` loaded from `~/.alpha/config.toml` with `ALPHA_*` environment overrides via `alpha-env`.
- **`crates/alpha-tui-render/src/control_center.rs`**: Native 8-view TUI Control Center (`Overview`, `Agents`, `DAG`, `Comms`, `Explorer`, `Git`, `Recovery`, `Analytics`).

### 1.2 Upstream DeskDive Audit (`lymvista/DeskDive` v0.3.0)
- **License**: Dual-licensed `MIT OR Apache-2.0` (compatible with ALPHA CODE's MIT license). DeskDive's own `NOTICE` explicitly excludes GPL helpers (such as OPENDIVE's `asr/`).
- **Architecture**: Split-control Rust binary (~17 MB) separating model planning (DeepSeek, Gemini Live, Ollama, OpenAI-compatible) from local capture, OS input injection, physical human-takeover safety gates, and a stdio MCP server.
- **Integration Decision**: Clean-room native Rust implementation in `crates/alpha-vision` (`#![forbid(unsafe_code)]`) backed by `crates/alpha-sys` OS wrappers, reusing ALPHA CODE's `alpha-env`, `alpha-config-types`, `alpha-swarm-core`, `alpha-plan`, `reqwest`, `tokio-tungstenite`, and `image` dependencies without duplicating API keys or adding CUDA/Electron bloat.

---

## 2. ALPHA VISION Architecture

### 2.1 Core Layers
1. **`alpha-sys::windows::desktop`** (Windows native OS layer, safe wrappers around Win32 GDI/DWM/User32):
   - Multi-monitor enumeration (`EnumDisplayMonitors`, `GetMonitorInfoW`, DPI scaling).
   - Window enumeration, foreground focus detection, and window focusing (`EnumWindows`, `GetForegroundWindow`, `GetWindowRect`, `SetForegroundWindow`).
   - On-demand BitBlt/DIBits BGRA capture for full virtual screen, monitor, window, or ROI, plus `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` for HUD exclusion.
   - Physical input monitoring (`GetCursorPos`, `GetLastInputInfo`, `GetAsyncKeyState(VK_ESCAPE)`) and `SendInput` mouse/keyboard/drag/scroll + `release_all_held_inputs()`.
2. **`crates/alpha-vision`** (`#![forbid(unsafe_code)]`):
   - `platform`: `DesktopBackend` trait with Windows, Linux X11, Linux Wayland (honestly reporting capture-oriented limits), macOS, and deterministic `MockDesktopBackend`.
   - `capture`: `CaptureManager` with reusable `FrameBufferPool`, ROI clamping, smart downscaling, PNG/JPEG encoding, and pre-encode privacy redaction rectangles.
   - `safety`: Local `SafetyController` state machine (`IDLE -> OBSERVING -> EXECUTING -> VERIFYING`, plus `PAUSED`, `REVIEWING`, `STOPPED`, `FAILED`), single-controller `DesktopSessionLease`, physical takeover detection, Double-Escape emergency stop, non-bypassable `PhysicalApprovalToken` for destructive actions, stale coordinate/geometry checks, sensitive app blocking, and bounded audit log.
   - `providers`: `VisionModelRouter` supporting DeepSeek, Google Gemini Live, Ollama, and OpenAI-compatible endpoints, enforcing `local_only` loopback checks and reusing `ALPHA_*` / standard env credentials.
   - `voice`: `VoiceController` supporting Text-Only, Local Whisper, Gemini Live Audio, and ALPHA Voice Bridge with explicit mic-active disclosure.
   - `mcp_server`: Native JSON-RPC 2.0 stdio MCP server exposing `desktop_observe`, `desktop_act`, `desktop_get_windows`, `desktop_get_session_status`, `desktop_pause`, `desktop_resume`, `desktop_stop`, and `desktop_annotate` through the exact same `SafetyController` path.
   - `agents`: Specialist profiles (`VisionObserver`, `DesktopOperator`, `BrowserQaAgent`, `UiInspector`, `VerificationAgent`) and 9-step DAG workflow builder.
   - `ui_server`: Self-contained Obsidian/Ivory/Steel/Periwinkle HTTP console & REST API with live preview, privacy indicators, provider selector, command bar, audit log, and physical confirmation overlay.

---

## 3. Platform Capability Matrix

| Platform | Screen Capture | Multi-Monitor | HUD Exclusion | Mouse & Keyboard Control | Notes |
|---|---|---|---|---|---|
| **Windows** | Full / Monitor / Window / ROI (Win32 GDI) | Yes | Yes (`WDA_EXCLUDEFROMCAPTURE`) | Yes (`SendInput`) | Native implementation in `alpha-sys` |
| **Linux X11** | X11 / SHM / Root capture (when `DISPLAY` active) | Yes | Window/overlay exclusion | XTest / X11 input | Requires active X11 `DISPLAY` |
| **Linux Wayland** | Portal / capture-oriented (`xdg-desktop-portal`) | Portal-dependent | Compositor-dependent | **No** (`mouse_control = false`, `keyboard_control = false`) | Wayland protocol sandboxing restricts arbitrary synthetic input |
| **macOS** | CoreGraphics / `screencapture` | Yes | Window-level exclusion | CoreGraphics `CGEvent` + AX (requires Accessibility & Screen Recording permissions) | Paired with existing `tool/computer` |

---

## 4. Real Measured ALPHA CODE Benchmarks

Measured directly via `alpha vision bench --iterations 5` on Windows (`win32-gdi-dwm`, `dev` unoptimized build, 1536x864 primary monitor):

| Metric | Measured Value |
|---|---|
| Platform / Display Server | `windows` (`win32-gdi-dwm`) |
| Frame Resolution & Encoded Size | `1536x864` (`309,774` bytes avg PNG) |
| Full Capture (Win32 BitBlt + privacy redaction + PNG encode) | **266.62 ms** avg (min `245.73 ms`, max `282.19 ms`) |
| Region-of-Interest (ROI) Capture | **78.39 ms** avg |
| Local Safety Gate Validation | **119.9 µs** avg |
| Estimated Peak Buffer Footprint | **5.36 MB** |

*(Upstream DeskDive benchmark numbers are never claimed as ALPHA CODE benchmarks.)*
