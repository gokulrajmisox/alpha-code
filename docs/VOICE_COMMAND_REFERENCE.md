# Voice Command Reference

All voice transcripts pass through `desktop/src-tauri/src/voice_intent.rs` before routing. Critical safety and playback commands resolve deterministically on the local machine with zero model latency.

---

## 1. Nine Intent Categories

| Category | Example Commands | Handler / Mode | Confirmation |
|---|---|---|---|
| **Cancellation & Interruption** | *"Stop"*, *"Stop what you're doing"*, *"Cancel"*, *"Abort"*, *"Emergency stop"*, *"Pause"*, *"Take control"* | `voice_interrupt_all` / `vision.take_control()` (cancels active executions, TTS, mic, and Vision) | Never required (always instant) |
| **System Controls** | *"Continue"*, *"Resume"*, *"Repeat that"*, *"Speak more slowly"*, *"Speak faster"*, *"Mute"* | `VoiceManager` / `AlphaVisionRuntime::resume` | Never required |
| **Screen Observation** | *"Explain what is happening on my screen"*, *"Describe this display"*, *"Read this window"* | `AlphaVisionRuntime` (`Guide` mode — zero mouse/keyboard actions) | Never required |
| **Desktop Navigation** | *"Open VS Code"*, *"Launch Chrome"*, *"Focus Notepad"* | `AlphaVisionRuntime` (defaults to `Dry Run` plan review) | Required for sensitive targets |
| **Computer-Use Execution** | *"Click ..."*, *"Scroll down"*, *"Type ..."*, *"Navigate to ..."* | `AlphaVisionRuntime` (`SafetyController`-gated; defaults to `Dry Run` review) | Required for delete/pay/send/install/publish/submit |
| **Agent Orchestration** | *"Create a research agent and a coding agent"*, *"Ask the reviewer agent to inspect"*, *"What is each agent doing?"* | `get_agents_snapshot` summary or composer dispatch | Follows workspace permissions |
| **Provider / Model Management** | *"Switch to my Hugging Face vision model"*, *"Use model ..."* | Opens **Settings → Models & providers** | Never changes keys automatically |
| **Project Engineering** | *"Run the tests"*, *"Fix the TypeScript errors in this project"*, *"Summarize the current project"* | Composer / `ExecutionManager` | Follows execution mode |
| **Conversation** | General questions and follow-ups | Composer / `ExecutionManager` | Follows execution mode |

---

## 2. Four Voice Interaction Modes

1. **Voice Dictation (Default)** — Converts speech into text directly inside the chat composer. `auto_submit` is `false` by default so you can inspect and edit before pressing Enter.
2. **Push-to-Talk (`Ctrl+Alt+Space`)** — Global shortcut triggers recording; press again (or release / press mic button) to transcribe. Press `Esc` to cancel recording without sending.
3. **Hands-Free Conversation** — Optional continuous VAD-guided turn-taking. Off by default; displays a clear recording strip with a Cancel control whenever active.
4. **Wake Word (Opt-in, Local Only)** — Disabled by default. Configured phrase (default: `"Hey Alpha"`) is matched locally by `strip_wake_phrase()`. Cloud STT endpoints are strictly forbidden during wake-word detection.
