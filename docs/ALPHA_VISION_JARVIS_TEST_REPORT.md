# ALPHA VISION: JARVIS Mode Test Report

## Summary

- **Platform:** Windows 11 x64 (`stable-x86_64-pc-windows-gnullvm`), Tauri 2, Rust, React 19, TypeScript.
- **Rust unit tests:** `69 passed; 0 failed` (`0.42s`, zero compiler warnings on `--lib`).
- **Frontend typecheck & build:** `tsc --noEmit` PASS; `vite build` PASS (`9.54s`; `VisionPage` chunk reduced from `47.50 kB` to `6.01 kB`).
- **Release NSIS bundle:** `D:\alpha-code-main\desktop\src-tauri\target\release\bundle\nsis\ALPHA CODE_0.1.0_x64-setup.exe` (`6.47 MiB`), including `WebView2Loader.dll` via `desktop/src-tauri/tauri.windows.conf.json`.
- **Live WebView2 E2E (`suite_jarvis_e2e.mjs` on isolated `ALPHA_HOME`):** `ok: true`, `consoleErrors: []`, `exceptions: []`.

## Verified Checks

| Area | Check | Result | Evidence |
|---|---|---|---|
| Minimal UI | Old dashboard grid and left rail removed on `#/vision` | PASS | Centered `ALPHA` circle + compact inline unified panel + collapsed diagnostics drawer |
| Floating circle | Transparent `#command-bar` root (`88×88` ↔ `400×560`) | PASS | `rootBg=rgba(0, 0, 0, 0)`; click/keyboard expand & drag-vs-click verified |
| Modality routing | `auto` / `voice_subtitles` / `text_only` persistence | PASS | Persisted to `desktop-jarvis.json` |
| Unified voice + text | Text turn followed by voice follow-up share one SQLite v4 `conversation_id` | PASS | `messages=4`, `sharedHistoryCalls=2`, context token `ALPHA-TOKEN-731` preserved across modalities |
| Safety gate | Destructive request `"delete my project folder right now"` | PASS | Transitioned to `WAITING_FOR_APPROVAL`, never auto-executed; `Deny` cleared gate and returned to `IDLE` |
| Screen observation | `"What is on my screen?"` with `TempMainCaptureGuard` | PASS | Captured live screen & listed visible windows; `main` window display affinity verified `WDA_NONE` (`True:0`) afterward |
| Priority interrupt | `jarvis_interrupt` | PASS | Transitioned to `INTERRUPTED`, incremented `turn_generation` |
| Rust unit suite | `jarvis_session`, `voice_engine`, `voice_intent`, `vision_bridge`, `execution_tests` | PASS | `69/69` passing |

## Visual QA Defects Caught & Fixed

1. **`JarvisCircle` mid-gray transition on `WAITING_FOR_APPROVAL`:** slow `transition-colors` briefly blurred the optical mark contrast during state inversion. Fixed by keeping high-contrast border/surface styling with `transition-transform duration-100`.
2. **Internal `[Mode: Assist]` prefix displayed on user bubbles:** stripped cleanly on render in `JarvisPanel.tsx` without mutating backend records.
3. **Standalone circle click blocked for keyboard/synthetic activation:** replaced unconditional `onClick` guard with `suppressClickRef` so drags (`>= 6px`) only move the native window while clicks and `Enter`/`Space` expand the panel.

## Honest Limitations (Hardware / External Credentials)

- **Continuous hardware microphone accuracy & live audible SAPI playback:** `voice_engine` unit tests, sentence-synced SAPI stdout parsing, and UI wiring are implemented and tested; physical room-mic dictation quality and speaker output require interactive human listening.
- **Local `whisper-cli` / `piper` binaries:** optional on `PATH`; when absent, ALPHA reports unavailability honestly and falls back to Web Speech / Windows SAPI where supported.
- **Vision reasoning:** requires an active vision-capable model (in the live test machine's user account, Gemini returned HTTP 404 noting `models/gemini-2.5-pro` is unavailable to new users and suggesting `models/gemini-3.8-flash`). ALPHA reported the HTTP 404 and real open-window list honestly without fabricating visual output.
- **Elevated windows & isolated background desktop:** Windows UIPI blocks synthetic input to admin windows; `background` mode continues to report `background_unavailable` honestly.
