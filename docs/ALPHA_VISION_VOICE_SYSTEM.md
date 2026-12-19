# ALPHA VISION Voice System

## Principles

- Local-first and honest about availability.
- Microphone capture occurs only on explicit user action (Push-to-talk or explicit Conversation Session toggle).
- Zero audio retention on disk: temporary WAV files created for `whisper-cli` are deleted immediately after transcription returns.
- Cloud STT is strictly refused for wake-word detection and whenever `privacy_mode` is `local_only`.
- Audio playback is never claimed if the TTS engine did not start successfully.

## Capture & VAD (`voice_engine.rs`)

- Native `cpal` capture downmixed and resampled to mono 16 kHz PCM16, bounded at 60 seconds (~1.92 MB).
- RMS energy Voice Activity Detection (`VadDetector`) with click-rejection debounce (`3` consecutive speech frames) and configurable silence hang time.
- Emits real RMS audio level (`0.0..1.0`) every ~80 ms via `alpha://voice-event` to drive the circular ring and compact waveform.

## Speech Recognition Engines

| Engine | Partial Subtitles | Final Transcription | Privacy |
|---|---|---|---|
| `web_speech` (WebView2 `SpeechRecognition`) | Yes (real-time interim results) | Yes | Browser/OS speech service (disclosed in UI) |
| `local_whisper` (`whisper-cli` + `ggml-*.bin`) | No (post-utterance) | Yes | Fully local; temp WAV removed immediately |
| `local_http` (OpenAI-compatible `/audio/transcriptions`) | No | Yes (multipart WAV upload) | Loopback allowed in `local_only`; non-loopback blocked unless `allow_cloud` |

Missing binaries, missing models, or denied microphone permissions surface explicit error states and fall back cleanly to text input.

## Text-to-Speech & Synchronized Subtitles

- Default zero-setup Windows engine: `System.Speech.Synthesis.SpeechSynthesizer` (SAPI).
- Optional local CLI engine: `piper` when installed on `PATH`.
- Browser fallback option: `web_speech` (`speechSynthesis`).
- **Real sentence synchronization (Windows SAPI):** text is split into bounded sentences and spoken sequentially by SAPI, writing `SENT:<index>` to stdout before each sentence and `DONE` after the last. A dedicated Rust reader thread emits `alpha://voice-event` with `{ state: "speaking", subtitle_index, subtitle_text, total_sentences, speaking: true }` so displayed subtitles match the actual sentence being spoken.
- **Immediate interruption:** `stop_speaking()` increments a monotonic playback generation counter and calls `Child::kill()` so playback stops immediately and stale watcher threads cannot emit outdated subtitle events.
- Configurable voice, speaking speed (`0.5×–2.0×`), and volume (`0–100%`).

## Response Modality

- **Auto (default):** spoken response + synchronized subtitles when the user spoke; text-only when the user typed.
- **Voice + subtitles:** always speak responses and show synchronized subtitles.
- **Text only:** never auto-speak.

Persisted in `~/.alpha/desktop-jarvis.json`.
