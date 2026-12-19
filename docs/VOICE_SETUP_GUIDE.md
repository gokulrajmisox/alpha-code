# Voice Setup Guide

ALPHA CODE Desktop provides working offline speech synthesis on Windows immediately out of the box and supports optional local neural STT/TTS binaries without mandatory cloud keys.

---

## 1. Out-of-the-Box Capabilities (Zero Setup)

- **Windows SAPI Text-to-Speech (`windows_sapi`)** — Available immediately on Windows 11 with zero VRAM and zero downloads (verified voices on this host: `Microsoft David Desktop (en-US)` and `Microsoft Zira Desktop (en-US)`).
- **Native Microphone Capture (`cpal`)** — Enabled inside `alpha-code-desktop.exe`. Open **Settings → Voice** to select your input device and adjust VAD sensitivity.
- **Global Shortcuts** — `Ctrl+Shift+Space` toggles the floating voice/command bar; `Ctrl+Alt+Space` toggles Push-to-Talk; `Esc` cancels recording or triggers emergency stop during active desktop automation.

---

## 2. Optional Local Speech-to-Text (`whisper.cpp`)

Because `whisper-cli` is not bundled into the desktop binary, install it separately only if you want local offline transcription:

1. Build or download `whisper-cli.exe` (`whisper.cpp`) and place its folder on your `PATH`.
2. Place a GGML model file in:
   - `%USERPROFILE%\.alpha\models\whisper\ggml-tiny.bin` (fastest CPU)
   - `%USERPROFILE%\.alpha\models\whisper\ggml-base.bin` (recommended default for 16 GB RAM / RTX 2050 4 GB VRAM)
   - `%USERPROFILE%\.alpha\models\whisper\ggml-small.bin` (higher accuracy, higher RAM)
3. Open **Settings → Voice**, confirm **Whisper CLI: installed**, choose `Local Whisper CLI` and your model size.

---

## 3. Optional Local Neural TTS (`Piper`)

1. Place `piper.exe` on your `PATH`.
2. In **Settings → Voice**, switch **Text-to-speech engine** to **Piper CLI**. If `piper` is absent, ALPHA CODE automatically falls back to Windows SAPI on Windows.

---

## 4. Multilingual Configuration & Honest Limits

**Settings → Voice → Input language** supports `auto`, `en` (English), `en-IN` (Indian English), `ta` (Tamil), and `hi` (Hindi).

- **Important:** Accurate Tamil (`ta`), Hindi (`hi`), and Indian English (`en-IN`) transcription requires a multilingual Whisper model (`base`, `small`, or `medium`, **not** `.en` English-only models).
- Spoken output in Tamil or Hindi requires installing the corresponding Windows speech language pack (Settings → Time & language → Speech) or a Piper voice model. ALPHA CODE only lists voices actually installed on the host.
