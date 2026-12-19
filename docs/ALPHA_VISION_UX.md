# ALPHA VISION & Product UX Guide

ALPHA CODE Desktop is organized around clarity for beginners while preserving full engineering control under contextual panels and **Advanced** toggles.

---

## 1. Five Primary Destinations

| Destination | Purpose |
|---|---|
| **Home** | Heading *"What would you like to accomplish?"*, natural-language composer (text, voice dictation, file & image attachments), and four quick actions: *Code a project*, *Control my desktop*, *Research something*, *Automate a workflow*. |
| **Projects** | Project gallery, workspace overview, **History** (project-scoped conversations), **Files**, **Changes** (Git status), **Checks**, **README**, and on-demand terminal drawer. |
| **Desktop** | Embedded ALPHA VISION workspace: monitor selector with DPI scale factor, change-gated screenshot preview + expand modal + annotation overlay, **Pause / Resume / Take Control / Stop (Esc)**, four modes, dry-run plan review, and collapsible permissions & action history. |
| **Agents** | Clean agent view with orchestrator/worker timeline, status, and optional **Advanced** toggle revealing routing topology (`AgentRelay`), inter-agent traffic, and task dependencies. |
| **Settings** | Universal AI providers (including Hugging Face Inference, Z.AI GLM, NaraRouter, OpenAI, Anthropic, Gemini, Ollama/LM Studio, custom OpenAI-compatible) with live **Discover models**, OS-vault write-only API keys, MCP servers, permissions, privacy, resources, and **Advanced CLI** + Keyboard Shortcuts. |

Secondary views (**Memory**, **Product**, **Activity**) remain fully accessible via the `Ctrl+K` Command Palette and contextual workspace links — no functionality was removed.

---

## 2. Floating Command Bar (`Ctrl+Shift+Space`)

- Opens as a borderless, always-on-top native Tauri window (`index.html#command-bar`) excluded from screen captures via `WDA_EXCLUDEFROMCAPTURE` on Windows (and also works as an in-app overlay when outside native Tauri).
- Draggable header persists preferred coordinates to `<ALPHA_HOME>/desktop-command-bar.json`.
- Includes text input, Web Speech voice toggle (with honest unavailable message when absent in WebView2), active model readout, 4 mode pills (`Guide`, `Dry Run`, `Act`, `Background`), plain-English status line, **Expand to Desktop**, and **Stop / Esc**.

---

## 3. Four Understandable Desktop Modes

1. **Guide** — Takes a screenshot, runs OCR/UI Automation inspection, and displays visual annotations. Zero mouse or keyboard input.
2. **Dry Run** — Prepares a numbered `DesktopPlan` listing target apps, risk ratings, and steps requiring confirmation. Zero mouse or keyboard input until the user clicks **Approve & Run**.
3. **Act** — Executes through `SafetyController` with UIA-first element grounding, physical user-input takeover pause, sensitive-action confirmation (`AgentGate`), and `Esc` emergency stop.
4. **Background** — Honestly evaluates whether isolated non-foreground GUI automation exists on the current OS session. When unavailable, ALPHA CODE reports `background_unavailable`, executes **0** actions, and offers a one-click switch to **Act** mode.

---

## 4. Plain-English Activity & Responsiveness

- Internal execution events (`execution.initializing`, `execution.tool.started`, `read_file`, `git_status`, etc.) are mapped to clear human-readable labels via `desktop/src/lib/plain-english.ts`.
- No fake percentage progress bars are ever rendered.
- Responsive layouts adapt from desktop (`1280×720`, `1440×900`, `1920×1080`) down to compact/mobile viewports (`480×800` bottom navigation bar) with `prefers-reduced-motion` honored throughout.
