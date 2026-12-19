# ALPHA VISION — Open-Source Reference Research

This report documents the architectural audit of four open-source desktop agent repositories inspected in an isolated external directory (`D:\alpha-tools\research-refs\`, outside the ALPHA CODE repository) prior to redesigning ALPHA CODE's desktop companion UX and integrating `alpha-vision` directly into `desktop/src-tauri`.

No code was copied wholesale from any reference repository. License terms, derivative-work restrictions, and required attribution notices were audited first.

---

## 1. Repository Summary

| Repository | Inspected Commit | Primary Stack | Declared License | Code Reuse Policy |
|---|---|---|---|---|
| `ThinkFlowLab/openSkydive` | `65e28b1` | Tauri 2 (`src-tauri`, Rust + TS/Vite) + Python bridge (`bridge/`) + Swift macOS helper | **Apache-2.0** | Reference patterns only (clean-room Rust/React implementation) |
| `lymvista/DeskDive` (v0.4.0) | `c5db6f5` | Pure Rust (`edition = "2024"`, `tiny-skia`, `cosmic-text`, `image`, `reqwest`, `tokio-tungstenite`, `ratatui`, `windows-sys`) | **MIT OR Apache-2.0** (excludes GPL `asr/` per `NOTICE`) | Reference patterns only (clean-room Rust implementation) |
| `Abhishek764/opensky` (v0.3.0) | `108f434` | Python (`>=3.10`, `openai`, `mss`, `Pillow`, `pyautogui`, `pynput`, `keyring`, `comtypes`) + Electron/TS desktop shell | **MIT** | Reference patterns only (clean-room Rust/React implementation) |
| `suitedaces/computer-agent` (`taskhomie` v0.1.0) | `92795e7` | Tauri 2 + React 19 + TypeScript + Rust (`framer-motion`, `lucide-react`, `three`, `zustand`) | **Non-standard modified Apache-2.0** (work-for-hire + irrevocable derivative grant-back) | **ZERO code copy allowed** — high-level concept reference only |

---

## 2. Detailed Audits

### 2.1 `ThinkFlowLab/openSkydive` (`65e28b1`)

- **License:** Apache-2.0 (`LICENSE` verified).
- **Architecture:** Split Tauri 2 desktop shell (`@tauri-apps/api ^2.13.0`, `@tauri-apps/plugin-global-shortcut ^2.4.1`, Vite `^8.4.4`, TypeScript `^7.0.2`) paired with a Python execution bridge (`bridge/openskydive_bridge/`) and macOS-specific Swift screen streaming.
- **Key Inspected Modules:**
  - `src-tauri/src/`: `agent.rs`, `app.rs`, `backend.rs`, `bar_spot.rs`, `esc_esc.rs`, `focus.rs`, `hands.rs`, `history.rs`, `key_hold.rs`, `keys.rs`, `layout.rs`, `permissions.rs`, `ring.rs`, `running_apps.rs`, `settings.rs`, `shortcuts.rs`, `tracker.rs`, `voice/`.
  - `bridge/openskydive_bridge/`: `arbiter.py`, `authorizer.py`, `confirmation.py`, `desk_input.py`, `element_labels.py`, `frame_source.py`, `gate.py`, `gui_actor.py`, `hands.py`.
- **Patterns Worth Adopting:**
  - Dedicated floating command bar placement memory (`bar_spot.rs`) so the bar reopens where the user last dragged it.
  - Hardware-level emergency Escape monitoring (`esc_esc.rs`) and focus tracking (`focus.rs`).
  - Explicit handoff/arbiter separation between observing, authorizing, confirming, and injecting input (`arbiter`, `authorizer`, `confirmation`, `gate`, `hands`).
  - Global shortcut toggle (`Ctrl+Shift+Space`) for summoning/dismissing the desktop bar.
- **Patterns Requiring Adaptation:**
  - `openSkydive` relies on `@tauri-apps/plugin-global-shortcut` and a Python bridge process. ALPHA CODE already runs a native Rust desktop layer (`crates/alpha-sys` + `crates/alpha-vision`) and keeps zero Python dependency on the synchronous control path.
  - On Windows without `tauri-plugin-global-shortcut` cached offline, ALPHA CODE implements native Win32 `RegisterHotKey` (`MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT`, `VK_SPACE`) directly in `crates/alpha-sys/src/windows_desktop.rs` with clean `UnregisterHotKey` shutdown.
- **Integration Risks:**
  - Cross-platform global shortcuts and `WDA_EXCLUDEFROMCAPTURE` differ across Windows, macOS, and Linux Wayland; capabilities must degrade honestly per platform.

### 2.2 `lymvista/DeskDive` (`c5db6f5`, v0.4.0)

- **License:** Dual-licensed `MIT OR Apache-2.0` (`LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE` verified). `NOTICE` explicitly documents upstream design credits (`opendyv`, `open-skydive`, `freefall`, Apache-2.0 portions of `OPENDIVE`, `Steelman-Labs/dexter`) and explicitly excludes the GPL-licensed `asr/` helper.
- **Architecture:** Pure Rust native runtime (~17 MB target design noted in prior audit of v0.3.0) with strict separation between model planning (`models/brain/*`, `models/decider/*`), local control/ownership/gates (`control/*`), OS desktop drivers (`desktop/{win32,x11,wayland,macos}.rs`), visual overlays (`overlay/*`), audio (`audio/*`), MCP (`mcp.rs`), and daemon IPC (`daemon/*`).
- **Key Dependencies (`Cargo.toml`):** `tokio`, `reqwest`, `tokio-tungstenite`, `image`, `tiny-skia`, `cosmic-text`, `ratatui`, `windows-sys`, `x11rb`, `cpal`, `xxhash-rust`, `tracing`, `serde`, `toml_edit`, `uuid`.
- **Key Inspected Modules:**
  - `src/control/`: `block.rs`, `canvas.rs`, `claim.rs`, `gate.rs`, `instant.rs`, `motion.rs`, `native.rs`, `owner.rs` (`admission`, `authority`, `dialogue`, `feedback`, `review`, `session`), `validation.rs`, `work.rs`.
  - `src/desktop/`: `driver.rs`, `geometry.rs`, `win32/{gdi,input,launcher,plan}.rs`, `x11/*`, `wayland.rs`, `macos/*`.
  - `src/models/`: `aggregate.rs`, `catalog.rs`, `routing.rs`, `brain/{anthropic,chat,deepseek,gemini_http,gemini_live,ollama,openai_compat,qwen_omni_realtime,responses,tools,transport}.rs`.
  - `src/overlay/`: `layout.rs`, `native.rs`, `panel/`, `win32.rs`, `x11.rs`, `wayland/`, `macos/`.
  - `src/verify/visual.rs`, `src/frame.rs`, `src/session.rs`, `src/mcp.rs`.
- **Patterns Worth Adopting:**
  - Single-owner session lease, admission/review/gate authority checks, and explicit physical-input takeover pause.
  - Content-fingerprinted / change-gated frame capture so idle desktops do not burn CPU, bandwidth, or vision tokens.
  - Honest verification after actions (`verify/visual.rs`) rather than blind action replay.
  - Split transport/provider routing across native HTTP/realtime APIs and local Ollama endpoints.
- **Patterns Requiring Adaptation:**
  - ALPHA CODE already implements an `#![forbid(unsafe_code)]` Rust crate (`crates/alpha-vision`) plus Win32 FFI in `crates/alpha-sys`. Instead of embedding DeskDive or adding `tiny-skia`/`cosmic-text`/`xxhash-rust` dependencies, ALPHA CODE extends its existing `AlphaVisionRuntime`, `CaptureManager`, `SafetyController`, and `ObservePlanActVerifyEngine` directly inside `desktop/src-tauri`.
- **Integration Risks:**
  - Must ensure `NOTICE` exclusions (such as OPENDIVE's GPL `asr/`) are never introduced into ALPHA CODE.

### 2.3 `Abhishek764/opensky` (`108f434`, v0.3.0)

- **License:** MIT (`Copyright (c) 2026 Abhishek and OpenSky contributors`, `LICENSE` verified).
- **Architecture:** Python desktop automation engine (`src/opensky/`, 23 modules) paired with an Electron/TypeScript shell (`desktop/`, Electron `45.7.0`, `@electron-forge`, Vite `^8.4.4`, TypeScript `^6.0.3`).
- **Key Dependencies (`pyproject.toml`):** `openai>=1.40`, `mss>=9.0`, `Pillow>=10.0`, `pyautogui>=0.9.54`, `pyperclip>=1.8`, `pynput>=1.7.6`, `keyring>=24`, `comtypes>=1.4` (Windows UI Automation). Optional: `faster-whisper`, `onnx-asr`, `pocket-tts`.
- **Key Inspected Modules:**
  - `src/opensky/`: `actions.py`, `agent.py`, `apps.py`, `bridges.py`, `cli.py`, `codex_server.py`, `commands.py`, `config.py`, `context.py`, `elements.py`, `engine.py`, `llm.py`, `logs.py`, `monitor.py`, `parakeet.py`, `safety.py`, `screen.py`, `secrets.py`, `speech.py`, `tools.py`, `voice.py`.
  - `desktop/src/`: `engine`, `main`, `preload`, `shared/ipc`, `ui/{bar,beacon,overlay,settings}` (summarized from directory inspection).
- **Patterns Worth Adopting:**
  - UI Automation-first element discovery on Windows (`comtypes` concept) before falling back to vision coordinates/OCR.
  - Clear visual distinction between the compact command bar, status beacon, overlay annotation mode, and settings UI.
  - OS-native credential storage (`keyring` concept — matched in ALPHA CODE by `secret_store.rs`).
- **Patterns Requiring Adaptation:**
  - Electron (`~hundreds of MB`) and Python (`pyautogui`, `pynput`, `mss`) runtime bloat are avoided; ALPHA CODE remains Tauri 2 + Rust (`alpha-vision` + `alpha-sys`).
- **Integration Risks:**
  - Python `pyautogui` lacks strict single-lease takeover guarantees; ALPHA CODE enforces all actions through `SafetyController`.

### 2.4 `suitedaces/computer-agent` (`92795e7`, `taskhomie` v0.1.0)

- **License — CRITICAL RESTRICTION:** Although titled "Apache License 2.0", the `LICENSE` file (`Copyright (c) 2024 Ishan Nagpal`) adds a non-standard clause stating that **all Derivatives**:
  1. *(i) constitute works for hire as defined under applicable intellectual property law*, and
  2. *(ii) automatically grant to the Original Rights Holder a perpetual, irrevocable, transferable, sublicensable right and license to use, modify, distribute, and commercialize such Derivatives without restriction or additional consideration.*
- **Compliance Decision:** **ZERO source code, CSS, prompts, icons, or assets may be copied or derived from `computer-agent`.** It is documented strictly as a high-level product concept reference.
- **Architecture Observed:** Tauri 2 + React 19 + TypeScript + Rust (`framer-motion`, `lucide-react`, `three`, `zustand`, `@tauri-apps/plugin-shell`) with `src-tauri/src/{agent,api,bash,browser,computer,lib,panels,permissions,storage,voice}.rs`.
- **High-Level Concepts Noted (Independently Implemented):**
  - Separating foreground GUI control ("Act") from isolated non-foreground execution ("Background" — where ALPHA CODE explicitly reports capability availability and refuses to pretend foreground mouse moves are background execution).
  - Compact floating bar + border/status overlay + voice entry point.
- **Integration Risks:**
  - Any accidental code reuse would taint ALPHA CODE's MIT / Apache-2.0 dual-licensing eligibility. Clean-room boundary is strictly enforced.

---

## 3. Architectural Synthesis for ALPHA CODE

Across the four audited references, ALPHA CODE combines the strongest compatible engineering ideas inside its own existing Tauri 2 + Rust + React 19 stack:

| Capability | ALPHA CODE Implementation |
|---|---|
| Single desktop runtime | Embed one `Arc<AlphaVisionRuntime>` inside `desktop/src-tauri` (`vision_bridge.rs`) — no competing Python/Electron engines. |
| Global shortcut & emergency Esc | Native Win32 `RegisterHotKey` (`Ctrl+Shift+Space`, `MOD_NOREPEAT`) + debounced `GetAsyncKeyState(VK_ESCAPE)` in `crates/alpha-sys/src/windows_desktop.rs`. |
| Capture exclusion & efficiency | `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` + change-gated frame capture (`ChangeGatedCaptureState`) with DPI metadata in `crates/alpha-vision/src/capture.rs`. |
| Four honest modes | `Guide` (read-only observe + annotations), `DryRun` (reviewed action plan, zero input), `Act` (`SafetyController`-gated UIA-first execution), `Background` (honest availability check; explicit fallback offer to `Act`, never faked). |
| Safety & human control | `PhysicalConfirmationGate`, `DesktopSessionLease`, physical user input takeover pause, extended `classify_action_risk` (messages, payments, deletes, installs, security settings, password fields never read), and instant **Take Control** / `Esc` stop. |
| Clean UX shell | 5-destination navigation (`Home`, `Projects`, `Desktop`, `Agents`, `Settings`), standalone draggable floating command bar (`#command-bar`), dynamic provider model discovery, and plain-English real-time activity feed. |
