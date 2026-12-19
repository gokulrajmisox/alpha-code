# Voice System Test Report

All tests below were executed on Windows (`stable-x86_64-pc-windows-gnullvm`, 16 GB RAM / RTX 2050 4 GB VRAM class host) against the compiled Rust backend and live release `alpha-code-desktop.exe`.

---

## 1. Automated Rust Unit Tests (`desktop/src-tauri`)

Command: `cargo test --offline --config "build.rustc-wrapper=''" --manifest-path desktop/src-tauri/Cargo.toml --lib`
Result: **`56 passed; 0 failed; 0 ignored`** (`0.38s`).

Voice-specific unit tests passing:

| Test | What It Verified |
|---|---|
| `voice_engine::tests::vad_rejects_brief_click_and_detects_speech_end` | Single keyboard-click RMS spike rejected; 3+ speech frames trigger `speech_started`; trailing silence ends utterance. |
| `voice_engine::tests::resamples_and_encodes_valid_pcm16_wav` | Stereo 48 kHz f32 resampled to mono 16 kHz PCM16 with valid RIFF/WAVE header and exact byte length. |
| `voice_engine::tests::settings_persist_and_cloud_stt_blocked_in_local_only_mode` | Atomic persistence of `en-IN`/`ta`/wake-phrase settings; cloud STT strictly refused when `privacy_mode == "local_only"` or wake-word active. |
| `voice_engine::tests::loopback_url_check_and_missing_whisper_reported_honestly` | Loopback vs remote URL check; missing `whisper-cli` / model reports honest error instead of fake transcription. |
| `voice_engine::tests::shutdown_and_stop_speaking_are_idempotent` | Repeated cancel/stop/shutdown calls succeed cleanly with zero leaked state. |
| `voice_intent::tests::classifies_all_nine_intent_categories_accurately` | Deterministic classification of `stop`, `pause`, `speak more slowly`, `repeat that`, `open VS Code`, `explain ... screen`, `scroll down`, `click Delete account` (flagged confirmation), multi-agent assignment (`researcher`, `coder`, `reviewer`), model switching, TypeScript error fixing, and chat fallback. |
| `voice_intent::tests::wake_phrase_strips_locally_and_secret_windows_block` | Local wake-phrase prefix stripping and password/payment window title blocking (`1Password`, `Checkout — Payment`). |

---

## 2. Live Native Windows WebView2 E2E (`suite_monochrome_voice_e2e.mjs`)

Executed against `desktop/src-tauri/target/release/alpha-code-desktop.exe` with isolated `ALPHA_HOME`:

| Check | Measured Output | Status |
|---|---|---|
| Windows SAPI availability | `sapiAvailable: true` | **Pass** |
| Real microphone device enumeration (`cpal`) | `micCount: 10` | **Pass** |
| Real installed TTS voice enumeration | `["Microsoft David Desktop", "Microsoft Zira Desktop"]` | **Pass** |
| Multilingual & speech-rate persistence | `savedInputLang: "en-IN"`, `savedRate: 1.2` | **Pass** |
| Screen observation intent → ALPHA VISION Guide | `intentObsRouted: "alpha_vision"` | **Pass** |
| Multi-agent intent parsing | `intentAgents: ["researcher", "reviewer"]` | **Pass** |
| Deterministic stop intent | `intentStopAction: "interrupt_all"` | **Pass** |
| Live SAPI TTS start + immediate interruption | `speakStarted: true`, `speakingAfterStop: false` | **Pass** |
| Unified `voice_interrupt_all` (mic + TTS + tasks + Vision) | `interruptAllOk: true` | **Pass** |
| Runtime cleanliness | `consoleErrors: []`, `exceptions: []`, `STDERR_LEN=0` | **Pass** |

---

## 3. Honest Gaps & Hardware Notes

- **`whisper-cli` and `piper` binaries** are not pre-installed on this host, so live neural audio-to-text transcription and Piper playback were not benchmarked. Both return clear setup instructions when missing; Windows SAPI works offline out of the box with zero VRAM.
- **Tamil (`ta`) and Hindi (`hi`)** language codes persist cleanly and pass through `-l` when multilingual Whisper is installed, but Windows SAPI on this host only has `en-US` voices installed (`David`, `Zira`).
- **Real spoken microphone capture** requires physical human speech in front of the microphone and was not synthesized automatically during E2E.
