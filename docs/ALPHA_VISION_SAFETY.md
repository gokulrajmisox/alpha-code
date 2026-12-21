# ALPHA VISION Safety & Approval

## Approval-Gated Action Classes

`needs_human_approval(...)` wraps `alpha_vision::computer_use::classify_action_risk` and `SafetyController`:

- **Critical / High (requires explicit human approval):**
  - Password managers, vaults, login/credential screens, checkout/billing/payment windows
  - Deleting, wiping, formatting, publishing, purchasing, paying, sending emails/messages
  - Software installation (`winget`, `choco`, `msiexec`, unallowlisted executables)
  - Destructive shell commands (`rm -rf`, `del /f`, `DROP TABLE`, `shutdown`, `format`)
  - Window-close shortcuts (`Alt+F4`), `Delete` key, security/firewall/registry tools
- **Safe operations** (e.g., observing screen, focusing windows, launching Notepad/Explorer/Chrome/VS Code) proceed without unnecessary friction.

## Interruption & Emergency Stop

- Global hotkey `Ctrl+Shift+Space` toggles floating assistant.
- `vision_cancel_task`, `jarvis_interrupt`, and voice commands `"stop"`, `"cancel"`, `"abort"`, `"emergency stop"` set cancellation, deny pending waiters, release OS held inputs (`release_all_held_inputs`), and halt the loop.
- `"pause"` / `"wait"` pause both `AlphaVisionRuntime` and `ComputerUseManager`; `"resume"` / `"continue"` resume cleanly.
- Raw screenshots and API keys are never written into task history logs.
