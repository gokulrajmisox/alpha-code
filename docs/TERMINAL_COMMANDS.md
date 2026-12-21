# ALPHA CODE & ALPHA VISION — Global Terminal Commands

All terminal wrappers live in `C:\Users\gokul\.local\bin\` (on user `PATH`) with paired `.ps1` and `.cmd` shims so every command works identically in **PowerShell**, **Windows Terminal**, and **Command Prompt (`cmd.exe`)**.

## Security Model

- **Zero raw API keys** are written into any script or repository file.
- `_alpha_env.ps1` reads keys silently in-memory at runtime from `$env:ALPHA_KEYS_FILE` (defaulting to `C:\Users\gokul\OneDrive\Desktop\New Text Document.txt`).
- Existing process environment variables are never overwritten.
- Key values are never printed or logged.

| File label | Env var(s) loaded |
| --- | --- |
| `hugging face` | `HF_TOKEN` |
| `glm` | `ZHIPU_API_KEY`, `ZAI_API_KEY` |
| `nara router` | `NARAROUTER_API_KEY` |
| `groq` | `GROQ_API_KEY` |
| `open router` | `OPENROUTER_API_KEY` |
| `gemini` | `GEMINI_API_KEY` |

## Primary Commands

| Command | Purpose |
| --- | --- |
| `alpha [args...]` | Raw ALPHA CODE CLI (`target\release\alpha.exe` if present, else `target\debug\alpha.exe`) with keys loaded |
| `alpha-tui [args...]` | Launch interactive TUI (defaults: `-p groq -m openai/gpt-oss-20b`; override with `-p` / `-m`) |
| `alpha-run <prompt>` | Execute one prompt non-interactively and exit |
| `alpha-repl [args...]` | Plain non-TUI REPL mode (defaults: `-p groq -m openai/gpt-oss-20b`) |
| `alpha-vision [cmd]` | ALPHA VISION subsystem (`status`, `observe`, `bench`, `ui`, `mcp`; defaults to `status`) |
| `alpha-desktop` | Launch installed ALPHA CODE Desktop GUI detached |
| `alpha-serve [cmd]` | Background daemon (`alpha-serve` runs `serve`; `start` / `stop` / `reload` / `promote` route to `alpha server`) |
| `alpha-auth [cmd]` | Show credential readiness across all providers (defaults to `status`) |
| `. alpha-keys` | Dot-source in PowerShell to load API key env vars into your current shell (prints variable names only) |
| `alpha-help` | Print the terminal command cheat sheet |

## Common CLI Workflows

```powershell
# Launch interactive TUI (verified Groq default)
alpha-tui

# One-shot prompt
alpha-run "Reply with only: OK"

# Switch provider / model
alpha-tui -p groq -m openai/gpt-oss-120b
alpha-tui -p hugging-face
alpha-tui -p openrouter
alpha-tui -p zai

# Inside TUI, switch providers/models interactively with:
#   /model

# Check provider authentication & diagnose issues
alpha-auth
alpha provider list
alpha provider current
alpha model list
alpha provider-doctor

# MCP, Memory & Sessions
alpha mcp list
alpha mcp test <server>
alpha memory stats
alpha memory search "query"
alpha session rename <id> "<new title>"

# Background daemon
alpha-serve start
alpha-serve reload
alpha-serve stop

# ALPHA VISION
alpha-vision status
alpha-vision observe
alpha-vision bench
alpha-vision ui

# Desktop GUI
alpha-desktop
```

## Notes on Verified Live Provider Status

- **Groq (`openai/gpt-oss-20b`)**: verified live (`alpha-run "Reply with only: OK"` returned `OK`, exit code `0`). Default model `llama-3.1-8b-instant` returned `404` on this account, so wrappers default to `openai/gpt-oss-20b`.
- **Hugging Face (`hugging-face`)**: note the CLI flag uses a hyphen (`hugging-face`, not `huggingface`); last probe returned `402 Payment Required` (credits exhausted).
- **Z.AI (`zai`)**: credential present; last probe returned `429` (`Insufficient balance or no resource package`).
- **Gemini**: OAuth probe returned `400 API_KEY_INVALID` on the tested path; `GEMINI_API_KEY` is loaded for `gemini-api`.
