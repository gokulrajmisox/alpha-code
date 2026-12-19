# Voice System Architecture — ALPHA CODE & ALPHA VISION

This document details the unified local-first voice engine embedded inside `desktop/src-tauri` (`#![forbid(unsafe_code)]`) and backed by native Win32 hotkey registration inside `crates/alpha-sys`.

---

## 1. Separation of Responsibilities

```
UI Surfaces (PromptComposer.tsx, FloatingCommandBar.tsx, VisionPage.tsx, SettingsPage.tsx)
   │  Typed Tauri IPC (`desktop/src/lib/ipc.ts`) + `alpha://voice-event` / `alpha://voice-ptt-triggered`
   ▼
desktop/src-tauri/src/voice_engine.rs  (#![forbid(unsafe_code)])
   ├── Audio Capture   — `cpal 0.15` input stream on dedicated OS thread (bounded 60s / ~1.92 MB)
   ├── Resampler       — Mono downmix + linear resample to 16 kHz PCM16
   ├── VAD             — `VadDetector` (RMS threshold from sensitivity + 3-frame click rejection + silence hang)
   ├── WAV Encoder     — Pure-Rust RIFF PCM16 encoder (no external crate needed)
   ├── STT Adapters    — `local_whisper` (zero-retention temp WAV deleted immediately),
   │                     `local_http` (loopback enforced in `local_only` / wake-word mode),
   │                     `web_speech` (browser/WebView dictation option)
   └── TTS Playback    — Bounded queue (`MAX_TTS_QUEUE = 8`), `Child::kill()` interruption,
                         Windows SAPI (default offline, zero VRAM) / Piper CLI / Web Speech
   ▼
desktop/src-tauri/src/voice_intent.rs  (#![forbid(unsafe_code)])
   ├── 9 explicit intent categories
   ├── Deterministic fast-paths (Stop / Cancel / Pause / Resume / Repeat / Rate / Mute)
   ├── Local `strip_wake_phrase()` prefix matcher
   └── `contains_password_or_secret_context()` foreground window safety block
   ▼
Authoritative Runtime Handlers (`desktop/src-tauri/src/lib.rs`)
   ├── `ExecutionManager` (cancellation propagation & chat/engineering tasks)
   ├── `AlphaVisionRuntime` (`Guide` / `DryRun` / `Act` / `Background`, `SafetyController`, `take_control`)
   └── `VoiceManager` (`adjust_speech_rate`, `repeat_last`, `mute_mic`, `shutdown`)
```

---

## 2. Resource Limits & Lifecycle Guarantees

- **No blocking UI or main thread:** Audio capture executes inside a named `alpha-voice-capture` thread; TTS executes inside a cancellable child process (`CREATE_NO_WINDOW` on Windows).
- **Bounded memory:** Capture buffer strictly capped at `960,000` PCM16 samples (`60 s @ 16 kHz` ≈ `1.92 MB`). TTS queue capped at `8` entries.
- **No leaked streams or orphaned playback:** `CaptureHandle` implements `Drop` (signals stop + joins thread + closes `cpal::Stream`). `VoiceManager::shutdown()` runs inside `RunEvent::Exit` and `Drop`.
- **No duplicate recordings:** `start_recording()` is idempotent when a capture handle is already active.
- **Hardware-aware defaults (16 GB RAM / RTX 2050 4 GB VRAM):** Zero persistent VRAM allocation. Windows SAPI runs with zero VRAM and zero downloads; optional Whisper CLI defaults to `base` on CPU/on-demand.

---

## 3. Global Shortcuts (`crates/alpha-sys/src/windows_desktop.rs`)

| Shortcut | Win32 Hotkey | Action |
|---|---|---|
| `Ctrl+Shift+Space` | `MOD_CONTROL \| MOD_SHIFT \| MOD_NOREPEAT`, `VK_SPACE` | Toggle borderless always-on-top floating command bar (`#command-bar`). |
| `Ctrl+Alt+Space` | `MOD_CONTROL \| MOD_ALT \| MOD_NOREPEAT`, `VK_SPACE` | Emit `alpha://voice-ptt-triggered` to start/stop Push-to-Talk recording. |
| `Esc` | Edge-triggered `GetAsyncKeyState(VK_ESCAPE)` (active only during `Act` mode) | Trigger emergency stop & release held inputs. |

Both `RegisterHotKey` registrations are cleanly unregistered when `hotkey_stop` is set during `RunEvent::Exit`.
