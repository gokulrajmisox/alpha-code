# ALPHA VISION Rebuild — Verification & Test Report

**Date:** 2026-12-19
**Binary:** `D:\alpha-code-main\desktop\src-tauri\target\release\alpha-code-desktop.exe`
**Isolation:** Temporary `ALPHA_HOME` and `WEBVIEW2_USER_DATA_FOLDER` inside `D:\alpha-tools\tmp\`. Real `~/.alpha` untouched.

## 1. Automated Build & Unit Tests

| Check | Result | Details |
|---|---|---|
| `npm run typecheck` (`tsc --noEmit`) | **PASS** | `0` errors |
| `npm run build` (`tsc -b && vite build`) | **PASS** | `9.57s`; `VisionPage` chunk: `47.51 kB` (`13.70 kB` gzip) |
| `cargo test --offline --config "build.rustc-wrapper=''" --manifest-path desktop/src-tauri/Cargo.toml --lib` | **PASS** | `65 passed; 0 failed` (`0.40s`) — includes `capture_target_parses_window_and_active_window`, `element_grounding_ranks_accessibility_and_flags_ambiguity`, `vision_timeline_persists_filters_and_clears`, `vision_capability_check_flags_text_only_model_honestly`, `gated_capture_reports_changed_then_unchanged` |
| Release binary build (`--features tauri/custom-protocol`) | **PASS** | `0` errors (3 pre-existing dead-code warnings) |

## 2. Native Windows E2E Suite (`suite_vision_openskydive_e2e.mjs`)

**Result:** **11 / 11 PASS** (`consoleErrors: []`, `exceptions: []`, `stderrLen: 0`).

| Check | Status | Evidence |
|---|---|---|
| `noLeftSidebarOnVision` | **PASS** | Left `CHATS` rail automatically hidden on `#/vision` even with `railOpen=1` in `localStorage` |
| `noRightDashboardPanel` | **PASS** | Right intelligence sidebar and circular orb completely removed |
| `fourLargeStartButtons` | **PASS** | Confirmed `Ask Alpha`, `Watch My Screen`, `Control My Desktop`, `Automate a Task` visible on idle welcome |
| `monochromeZeroBlue` | **PASS** | Dark `--accent` verified `#F4F4F2` |
| `selfWindowCaptureExcluded` | **PASS** | Real Win32 capture `1920×1080`, `hud_excluded: true` via `WDA_EXCLUDEFROMCAPTURE` |
| `selfWindowFilteredFromTargets` | **PASS** | `14` external visible windows listed; ALPHA CODE windows excluded |
| `modesHonesty` | **PASS** | `DRY RUN` returned `plan_ready` with `0` actions; `BACKGROUND` returned `background_unavailable` with `0` actions |
| `visionCapabilityAndMultimodal` | **PASS** | Text-only provider returned `capability_mismatch: true`; multimodal mock provider received real PNG `image_url` data URL and returned `OK_IMAGE_RECEIVED` |
| `emergencyStopAndReset` | **PASS** | `stop` transitioned safety state to `STOPPED`; `reset` returned to `IDLE` |
| `floatingPillCompactAndExpanded` | **PASS** | Pill rendered cleanly in compact single-row (`640×48`) and expanded task-panel states |
| `homeNavigationAndRailRestored` | **PASS** | Navigating back to `#/home` restored the left `CHATS` rail cleanly |

## 3. Visual QA Findings & Follow-up Polish

Inspected all 5 screenshots from the native Windows binary:
- `shot_os_01_welcome_dark_1280.png` — Clean centered welcome with 4 large monochrome buttons, zero sidebars/orbs, subtle bottom utility links.
- `shot_os_02_welcome_light_1280.png` — Matching crisp monochrome light theme.
- `shot_os_03_watch_screen_dark_1280.png` — Real `1920×1080` capture showing the actual window directly behind ALPHA CODE (confirming **recursive mirror capture is eliminated** on Windows 11), with history thumbnails `#2` and `#1`.
- `shot_os_04_pill_compact.png` & `shot_os_05_pill_expanded.png` — Polished after inspection:
  1. Replaced duplicate top input while expanded with active task title / `"ALPHA VISION"`.
  2. Added right-side chevron to the expanded pill's mode `<select>` and removed the double focus ring on the follow-up `<input>`.
  3. Capped `DesktopObservationSurface` preview height to `max-h-[380px]` so the Watch My Screen header, image, history, and composer fit more cleanly at `1280×800`.

## 4. Not Yet Live-Tested in This Session

- Live physical microphone speech-to-text dictation (depends on local Whisper/microphone permission state on the user's host).
- Live `ACT` physical mouse/keyboard injection against an external desktop app (deliberately avoided during automated QA so we don't disrupt the user's open desktop apps).
- Live multimodal VQA against a paid remote vision provider (external account credits/network).
