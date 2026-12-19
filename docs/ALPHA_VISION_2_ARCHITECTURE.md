# ALPHA VISION — OpenSkydive-Inspired Architecture & UX Rebuild

**Date:** 2026-12-19
**Primary Interaction Reference:** `ThinkFlowLab/openSkydive` (Apache-2.0 — clean-room architecture & layout inspiration only; zero code, mascot, logo, or branding copied).

## 1. Design Philosophy & Structural Reset

ALPHA VISION replaced the dashboard layout (left chat sidebar, right intelligence panel, decorative circular orb, permanent Timeline/Safety tabs, and tiny mode tabs) with two calm, native desktop-assistant states:

1. **Compact Floating Command Pill (`FloatingCommandBar.tsx` + native window `command-bar`)**
   - Default global hotkey: `Ctrl+Shift+Space` (native Win32 `RegisterHotKey` inside `crates/alpha-sys`).
   - Dimensions: `640px` fixed width (`48px` collapsed single row, `rounded-[24px]`), positioned top-center by default, draggable with persisted coordinates (`desktop-command-bar.json`).
   - Contains: drag grip, monochrome state dot, original `AlphaVisionMark`, command input / active task title, live status label, Mic toggle, `Pause`/`Stop` while executing, Expand/Collapse chevron, and Dismiss (`X`).
   - Height-only expansion (`62px` → `460px` via `resize_command_bar`) prevents horizontal jumping.
2. **Idle Welcome + Expanded Task Panel (`AlphaVisionWorkspace.tsx`)**
   - The left `CHATS` rail automatically hides on `route === "vision"` (`AppShell.tsx`) so ALPHA VISION gets an uncluttered, full-width canvas.
   - **Idle Welcome:** Four large, obvious start buttons (`2×2` grid):
     - **Ask Alpha** — natural text/voice conversation via the selected model.
     - **Watch My Screen** — read-only `GUIDE` capture, active window reading, OCR/UI Automation grounding, and visual analysis.
     - **Control My Desktop** — natural instruction with permissions, safety confirmations, and `ACT` execution.
     - **Automate a Task** — multi-step `DRY RUN` plan-first workflow before approved execution.
   - **Expanded Task Panel:** Clean centered thread (`max-w-[700px]`, widening to `max-w-[1140px]` when Screen Viewer is active) showing task title, `Pause`/`Resume`/`Take Control`/`Stop`, real step progress list, conversation turns, inline `AgentGate` confirmation, dry-run plan review, follow-up input with contextual mode `<Select>` and provider `<Select>`, and a collapsed-by-default **Run inspector**.
   - **Progressive-Disclosure Drawers:** `Permissions` (`read_only` / `approval_required` / `trusted`) and `History` (`ExecutionTimeline` with search, mode/status filters, JSON export, clear) open on demand from subtle footer links.

## 2. Recursive Screen Capture Fix (`WDA_EXCLUDEFROMCAPTURE`)

- **Root Cause:** Previously, `SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE)` was applied only to the standalone `command-bar` window — not to the `main` ALPHA CODE window — causing full-screen previews inside `VisionPage` to capture themselves recursively.
- **Fix (`desktop/src-tauri/src/vision_bridge.rs` + `lib.rs`):**
  - Added `exclude_self_windows_from_capture(app, state)` applying Win32 `WDA_EXCLUDEFROMCAPTURE` to both `main` and `command-bar` on startup and before every `vision_capture_gated` call.
  - Added `self_excluded: AtomicBool` so `GatedCaptureReply.hud_excluded` reports the actual Win32 affinity result instead of assuming success.
  - Filtered ALPHA CODE's own windows (`"ALPHA CODE"`, `"ALPHA CODE Command Bar"`, `"ALPHA VISION"`) out of `vision_list_windows`.
- **Verified:** Real Windows 11 capture returned `1920×1080` with `hud_excluded: true` showing the real background window directly behind ALPHA CODE (zero mirror loop).

## 3. Backend Capabilities Added (Preserving Existing Contracts)

- `vision_list_windows` — visible external windows sorted foreground-first.
- `vision_frame_history` / `vision_clear_frame_history` — bounded in-memory ring (`8` PNG frames) powering screenshot history and the before/after comparison slider.
- `vision_ground_target` — ranked UI Automation + OCR candidate matching with confidence score, ambiguity detection, frame freshness, and recommended strategy.
- `vision_analyze_screen` — multimodal screen analysis supporting OpenAI-compatible, Anthropic Messages, Gemini native, and Ollama native image payloads; honestly reports `capability_mismatch: true` with configured vision-capable alternatives when a text-only model is chosen.
- `vision_get_timeline` / `vision_clear_timeline` — atomic JSON timeline persistence (`vision-timeline.json`, capped at `120` records, zero screenshot bytes or API keys).
- `resize_command_bar` — smooth fixed-width height-only native resizing for the floating command pill.
- Removed decorative `AlphaIntelligenceCore.tsx` circular orb component.

## 4. Strict Monochrome System

- Zero blue accents anywhere (`--accent: #F4F4F2` dark / `#141416` light).
- Bundled Geist Sans & Geist Mono typography.
- Restrained semantic indicators strictly for status dots, approvals, and errors.

## 5. Honest Platform Boundaries

- `GUIDE` mode is strictly read-only.
- `DRY RUN` generates plans without executing input actions.
- `BACKGROUND` mode honestly reports `background_unavailable` on Win32 GDI/`SendInput` desktops rather than pretending foreground mouse moves run in the background.
- Vision capability validation checks declared provider/model metadata honestly; it never simulates image understanding on text-only models.
