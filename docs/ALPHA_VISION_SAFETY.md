# ALPHA VISION Safety & Permissions

## Priority Hierarchy

1. **Emergency stop** (`Escape` during execution, Stop button, or voice `"stop everything"` / `"emergency stop"`)
2. **Explicit user interruption** (new speech or text input cancels TTS, bumps `turn_generation`, cancels active execution, drops queued speech)
3. **Safety confirmation** (`WAITING_FOR_APPROVAL`)
4. **Active task**
5. **Background activity**

## Approval Gates

Explicit human approval is required before executing:
- Deleting, wiping, or overwriting files outside permitted edits
- Sending messages, emails, or publishing content
- Payments, purchases, checkouts, or billing forms
- Installing/uninstalling software or modifying system security configuration
- Closing application windows or running destructive shell commands
- Entering or reading credential/password/token fields

Ambiguous spoken transcriptions never trigger destructive actions automatically; ALPHA asks for clarification or places the proposed action in `WAITING_FOR_APPROVAL`.

## Privacy Boundaries

- **Microphone:** explicit activation only. Continuous listening sessions display a visible active indicator and expose an explicit **End session** button.
- **Sensitive windows:** `contains_password_or_secret_context` blocks voice command dispatch when a password manager, login, API key, credential, checkout, or billing window is focused.
- **Screenshot exclusion:** only the floating `command-bar` HUD remains excluded (`WDA_EXCLUDEFROMCAPTURE`); the main window returns to `WDA_NONE` immediately after internal captures so standard OS screenshot shortcuts (`Win+Shift+S`, `PrtSc`) continue working.
- **Zero audio retention:** temporary WAV buffers are deleted immediately after local transcription.
- **Secret redaction:** prompts, subtitles, TTS strings, and persisted SQLite messages pass through `redact_secrets`.
- **Permission profiles:** `read_only`, `approval_required` (default), and `trusted` are controlled through `AlphaVisionRuntime::set_permission_profile`.
