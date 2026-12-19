# ALPHA VISION: JARVIS Mode Architecture

## Overview

ALPHA VISION is the eyes, ears, voice, and hands of ALPHA CODE. ALPHA CORE remains the single intelligence and orchestration engine. Users interact with one persistent entity—**ALPHA**—through one floating circular desktop companion (`Ctrl+Shift+Space`), one continuous conversation, one voice, and one unified voice + text session.

Internal subsystems (execution harness, model routing, desktop perception, OCR, UI Automation, SQLite persistence, safety gates) stay hidden behind optional diagnostics.

## Single-Session Pipeline

```text
Microphone (Push-to-talk / Explicit Conversation Session)  ─┐
                                                            ├─► jarvis_session::JarvisManager
Text Composer (Markdown / Files / Screenshots)            ─┘       │
                                                                    ├─► 1. Sensitive-window check
                                                                    ├─► 2. Persist user message (SQLite v4 `conversations`)
                                                                    ├─► 3. Fast deterministic intent router (`voice_intent`)
                                                                    │      • Emergency stop / interrupt / pause / resume
                                                                    │      • Repeat / speech rate / be quiet / end session
                                                                    │      • Safe app launch / window switch / window state
                                                                    ├─► 4. Desktop perception (`TempMainCaptureGuard` + `AlphaVisionRuntime`)
                                                                    │      • Screen capture + UI Automation + OCR + grounding
                                                                    │      • Vision model analysis (or honest local fallback)
                                                                    ├─► 5. ALPHA CORE `ExecutionManager` (existing harness)
                                                                    │      • Bounded iterations, tool calls, timeouts, cancellation
                                                                    │      • Shared `conversation_id` context across voice & text
                                                                    ├─► 6. Persist assistant reply (same SQLite v4 conversation)
                                                                    └─► 7. Response modality router
                                                                           • Auto / VoiceSubtitles → real TTS + sentence subtitles
                                                                           • TextOnly → visible streaming text only
```

## Authoritative 14-State Lifecycle

`IDLE`, `LISTENING`, `TRANSCRIBING`, `UNDERSTANDING`, `THINKING`, `OBSERVING`, `PLANNING`, `WAITING_FOR_APPROVAL`, `EXECUTING`, `VERIFYING`, `SPEAKING`, `INTERRUPTED`, `COMPLETED`, `ERROR`.

Every transition is emitted over `alpha://jarvis-event` with a monotonic `turn_generation` counter. Any interruption or new conversation increments `turn_generation` so stale completions, tool events, or queued speech are dropped.

## Native Floating Window

- Reuses the existing Tauri `command-bar` WebviewWindow (`index.html#command-bar`).
- Configured with `transparent(true)`, `decorations(false)`, `shadow(false)`, `always_on_top(true)`, `skip_taskbar(true)`.
- Collapsed size: `88×88` logical pixels (60px circular ALPHA button + state ring + subtle shadow).
- Expanded size: `400×560` logical pixels, anchored to the circle's monitor position so it expands upward near the bottom edge or downward near the top edge.
- Window position persists atomically in `~/.alpha/desktop-command-bar.json`.
- Excluded from internal ALPHA VISION captures (`WDA_EXCLUDEFROMCAPTURE`) while leaving the main `ALPHA CODE` window capturable by OS screenshot tools (`WDA_NONE`).
- Global shortcut: `Ctrl+Shift+Space` (reuses `alpha_sys::windows::desktop::spawn_global_hotkey_listener`).

## Reused Modules

- `desktop/src-tauri/src/voice_engine.rs` — `cpal` capture, RMS VAD, whisper-cli/HTTP STT, interruptible Windows SAPI/Piper TTS with sentence-synchronized subtitle events.
- `desktop/src-tauri/src/voice_intent.rs` — deterministic local intent classification and sensitive-window blocking.
- `desktop/src-tauri/src/vision_bridge.rs` — `TempMainCaptureGuard`, gated capture, grounding, multimodal analysis, floating window lifecycle.
- `desktop/src-tauri/src/execution_harness.rs` — single authoritative execution engine (no duplicate harness).
- `crates/alpha-memory/src/conversations.rs` — SQLite v4 `conversations` and `conversation_messages`.
- `crates/alpha-vision` — `AlphaVisionRuntime`, `SafetyController`, `ObservePlanActVerifyEngine`, Windows UI Automation and input backend.
