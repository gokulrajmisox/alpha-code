# Voice Privacy & Security Policy

Voice interaction in ALPHA CODE & ALPHA VISION is local-first, opt-in, and privacy-preserving by default.

---

## 1. Core Privacy Guarantees

- **No silent microphone activation:** Microphone streams (`cpal`) open only after an explicit user click or the user-invoked `Ctrl+Alt+Space` Push-to-Talk shortcut.
- **Zero audio retention by default:** Captured PCM16 buffers live strictly in bounded RAM (`<= 1.92 MB`, max 60 seconds) and are dropped immediately upon stop/cancel. When invoking local `whisper-cli`, the temporary WAV file is deleted immediately after reading stdout.
- **Cloud STT blocked in `local_only` mode:** Non-loopback endpoints are strictly rejected whenever `privacy_mode == "local_only"` (default) or during wake-word detection. Whenever a non-loopback endpoint is explicitly enabled, the composer displays a visible **Cloud STT** badge.
- **Wake-word privacy:** Wake-word matching runs purely locally (`strip_wake_phrase`). Background audio is never streamed to a cloud provider for wake-word detection.
- **Password & payment window protection:** `voice_process_transcript` checks the active foreground window title via `contains_password_or_secret_context()` and blocks dispatch while password managers (`1password`, `bitwarden`, `keepass`, `lastpass`, `keychain`) or credential/payment screens (`password`, `secret`, `api key`, `login`, `checkout`, `credit card`, `billing`) are focused.
- **Secret scrubbing before speech:** Text sent to `VoiceManager::speak()` passes through `logger::redact_secrets()` so API keys or tokens are never spoken aloud.
- **Destructive desktop safeguards:** Voice commands cannot bypass `SafetyController` or `PhysicalConfirmationGate`. Sensitive commands (`delete`, `remove`, `pay`, `purchase`, `send`, `email`, `submit`, `install`, `publish`, `order`) require explicit human confirmation.

---

## 2. Visible Status Indicators

- While recording, the composer displays an active **5-bar monochrome waveform strip**, status message, optional **Cloud STT** badge, and **Cancel** button.
- Press `Esc` during recording to abort and immediately release the microphone stream.
- Calling `voice_interrupt_all` simultaneously cancels microphone capture, terminates TTS playback, halts active `ExecutionManager` tasks, and triggers ALPHA VISION emergency stop.
