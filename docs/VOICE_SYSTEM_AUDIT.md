# Voice System Audit — ALPHA CODE & ALPHA VISION

This audit documents the existing repository architecture, audio dependencies, host speech capabilities, and hardware constraints verified before implementing the unified local-first voice engine across ALPHA CODE Desktop and ALPHA VISION.

---

## 1. Existing Repository Architecture

| Component | Path | Status & Reuse Decision |
|---|---|---|
| Desktop Shell & IPC | `desktop/src-tauri/` (Tauri 2.13.1, Rust, `#![forbid(unsafe_code)]`) | **Reuse directly.** Hosts `AppState` with `ExecutionManager`, `DaemonClientManager`, `AlphaMemoryEngine`, and embedded `Arc<AlphaVisionRuntime>`. |
| Client Voice Crate | `crates/alpha-voice/` (`edition = "2024"`, `#![deny(unsafe_code)]`) | **Audit reference.** Implements client-only Nari streaming transcription, subscription WAV transcription, `cpal 0.15` optional capture (`voice-capture` feature), resampling, and `continuous`/`dictation` modules. Not directly linked into `desktop/src-tauri` because `desktop-config` pulls in `alpha-base` (heavy server/TUI stack) and Nari requires an external API key. |
| Vision Voice Controller | `crates/alpha-vision/src/voice.rs` | **Preserve & integrate.** Holds `VoiceController`, `VoiceMode` (`TextOnly`, `LocalWhisper`, `GeminiLiveAudio`, `AlphaVoiceBridge`), and deterministic `parse_instruction` (`click`, `type`, `focus`, `scroll`). |
| Win32 FFI Boundary | `crates/alpha-sys/src/windows_desktop.rs` | **Reuse & extend.** Sole home for `unsafe` OS calls; already provides `spawn_global_hotkey_listener` (`RegisterHotKey` `Ctrl+Shift+Space` + edge-triggered `VK_ESCAPE`). Extended with `Ctrl+Alt+Space` Push-to-Talk hotkey registration. |
| Execution Lifecycle | `desktop/src-tauri/src/execution_harness.rs` | **Reuse directly.** Authoritative state machine with cancellation tokens, child-agent propagation, and SQLite persistence. |
| Frontend Composer & Bar | `desktop/src/components/shell/{PromptComposer,FloatingCommandBar}.tsx` | **Upgrade.** Previously used browser Web Speech API fallback only; now connected to native Rust `cpal` capture, VAD, local STT/TTS, intent routing, and real cancellation. |

---

## 2. Verified Offline Cargo Cache & Host Capabilities

Checked directly on the target Windows host:

- **Offline Cargo cache (`$env:USERPROFILE\.cargo\registry`):**
  - `cpal-0.15.3` — **Present** (usable directly in `desktop/src-tauri/Cargo.toml` with zero network downloads).
  - `windows-sys` (`0.48.0`, `0.59.0`, `0.60.2`, `0.61.2`, `0.101.0`) — **Present**.
  - `whisper-rs` / `rodio` / `hound` / `rubato` — Not cached offline; avoided in favor of lightweight pure-Rust PCM16 WAV encoding + linear resampling + CLI/HTTP adapters (`whisper-cli` / `piper` / Windows SAPI).
- **Host CLI tools on `PATH`:**
  - `ffmpeg` — **Present** (`ffmpeg-8.1.1-full_build`).
  - `python` — **Present** (WindowsApps alias).
  - `whisper-cli` / `whisper` — **Not installed on PATH.** Engine must detect dynamically and report honest setup instructions rather than fabricating transcription.
  - `piper` — **Not installed on PATH.** Engine must detect dynamically and fall back to native Windows SAPI when available.
- **Native Windows Speech Synthesis (SAPI):**
  - `System.Speech.Synthesis.SpeechSynthesizer` — **Available out of the box** (zero VRAM, zero downloads).
  - Installed voices verified:
    - `Microsoft David Desktop` (`en-US`)
    - `Microsoft Zira Desktop` (`en-US`)
  - Tamil (`ta`) and Hindi (`hi`) voices are **not** installed by default on this host; language configuration will store `auto|en|en-IN|ta|hi` accurately while honestly surfacing which SAPI/Piper voices are actually installed.

---

## 3. Target Hardware Constraints & Design Decisions

Target hardware profile: **16 GB RAM, RTX 2050 (4 GB VRAM), Windows 11**.

1. **Zero persistent VRAM consumption:** Do not keep large Whisper or neural TTS models resident in GPU memory.
2. **Default zero-setup local TTS:** Windows SAPI (`System.Speech.Synthesis.SpeechSynthesizer`) invoked in a cancellable child process (`CREATE_NO_WINDOW`) with `stop_speaking()` terminating playback immediately.
3. **Optional local neural STT/TTS:** Support `whisper-cli` (`tiny` / `base` / `small` / `medium` on CPU/on-demand) and `piper` CLI when installed by the user, plus loopback/configured HTTP OpenAI-compatible `/v1/audio/transcriptions` (strictly blocked for non-loopback endpoints when `privacy_mode == "local_only"` or during wake-word detection).
4. **Bounded memory & zero retention:**
   - Audio capture buffer capped at `60 s × 16,000 Hz = 960,000` PCM16 samples (`~1.92 MB` max).
   - TTS queue capped at `8` pending utterances.
   - Temporary WAV files written for local CLI transcription are deleted immediately after reading output (no audio retention by default).
5. **Privacy & Safety:** Explicit mic action only (no silent background recording); wake-word detection is opt-in and local-only; secret/password contexts are blocked from voice transcription; all destructive desktop actions route through `SafetyController` and `PhysicalConfirmationGate`.
