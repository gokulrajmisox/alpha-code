# ALPHA VISION Windows Control

All OS input control routes through `alpha_vision::platform::windows::WindowsDesktopBackend` (`crates/alpha-sys/src/windows/desktop.rs`), keeping `desktop/src-tauri` at `#![forbid(unsafe_code)]`.

## Supported Real Operations

- Mouse move, left/right/middle click, double click
- Mouse drag
- Scroll (`dx`, `dy`)
- Unicode text input (`SendInput`)
- Key combinations (`ctrl`, `alt`, `shift`, `win`, `enter`, `esc`, `tab`, `space`, arrows, `F1`–`F12`, alphanumerics)
- Window enumeration, focusing, and title-based app switching
- Safe app discovery & launching (`discover_installed_apps()`): Notepad, File Explorer, Chrome, Edge, VS Code, Windows Terminal, PowerShell, Paint, Calculator, Windows Settings

## Grounding & Bounds Validation

- `element_id` actions resolve center coordinates from the **fresh** `UnifiedObservation`.
- Fallback `click_coords` checks `validate_coords_in_bounds(x, y, screen_w, screen_h)` and verifies foreground window identity / frame ID via `SafetyController::execute_guarded`.
- Stale or out-of-bounds coordinates are rejected cleanly and trigger re-observation.
