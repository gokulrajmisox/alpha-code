# ALPHA VISION Desktop Control

## Capabilities & Mechanisms

ALPHA delegates authorized desktop operations through `crates/alpha-vision` (`AlphaVisionRuntime`) and `crates/alpha-sys` (`windows_desktop.rs`), preferring structured OS APIs over raw coordinates:

| Domain | Mechanism | Notes |
|---|---|---|
| Screen observation | `TempMainCaptureGuard` + `observe_gated` | Captures primary monitor, virtual desktop, or target window while keeping `main` capturable by OS screenshot tools |
| Window enumeration | `list_windows` (filters out ALPHA's own windows) | Tracks active foreground window for conversational context |
| UI element perception | Windows UI Automation + OCR (`AutoOcrEngine`) | Accessibility labels ranked above OCR fallback |
| Grounding & visual QA | `ground_target_impl` + `analyze_screen_impl` | Checks model vision capability honestly; falls back to local OCR/UIA summary when text-only |
| Application launch | Safe allowlisted launcher (`code`, `notepad.exe`, `calc.exe`, `explorer.exe`, `chrome.exe`, `msedge.exe`, `wt.exe`/`powershell.exe`, `ms-settings:`) | Verifies launched window appears via `list_windows` |
| Window management | Focus / minimize / maximize / restore / close (`ExtendedDesktopAction::WindowManage`) | `Close` classified as `High` risk (requires approval in `ApprovalRequired` mode) |
| Mouse & keyboard | `DesktopAction` via Win32 `SendInput` | Guarded by `SafetyController`, active lease, and physical `Escape` emergency stop |
| Engineering & files | Existing `ExecutionManager` workspace tools | `read_file`, `list_dir`, `search_files`, `git_status`, `git_diff`, `write_file`, `run_command` |

## Limitations

- Elevated (administrator) Windows processes block synthetic `SendInput` from non-elevated processes due to Windows UIPI.
- Background isolated desktop control (controlling a hidden virtual desktop without touching the user's cursor) is not implemented on Windows; `background` mode reports `background_unavailable` honestly.
- Vision model reasoning requires a vision-capable model; text-only models trigger an explicit capability fallback rather than fabricating visual understanding.
