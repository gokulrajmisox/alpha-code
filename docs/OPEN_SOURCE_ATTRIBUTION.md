# Open-Source Attribution & Clean-Room Boundary

This document records attribution and licensing boundaries for open-source projects studied during the ALPHA CODE UX Redesign and ALPHA VISION desktop integration. It complements the root [NOTICE](../NOTICE) file and [ALPHA_VISION_ARCHITECTURE_AND_LICENSING.md](./ALPHA_VISION_ARCHITECTURE_AND_LICENSING.md), without removing or altering any existing copyright notice or license.

---

## 1. ALPHA VISION Reference Projects Audited

All four repositories were inspected strictly outside the repository (`D:\alpha-tools\research-refs\`) to evaluate design patterns. **No application source code, assets, model weights, or GPL helpers were copied into ALPHA CODE.**

### 1.1 `lymvista/DeskDive` (v0.4.0, commit `c5db6f5`)
- **URL:** https://github.com/lymvista/DeskDive
- **License:** `MIT OR Apache-2.0` (compatible with ALPHA CODE).
- **Upstream Notice Preserved:** DeskDive's `NOTICE` credits `opendyv` (Apache-2.0), `open-skydive` (MIT OR Apache-2.0), `freefall` (MIT), Apache-2.0 portions of `OPENDIVE`, and `Steelman-Labs/dexter` (Apache-2.0), and explicitly **excludes** OPENDIVE's GPL-licensed `asr/` helper.
- **Usage in ALPHA CODE:** Architectural reference only (session lease, human-takeover safety gates, change-gated frame capture, visual verification loop). Clean-room native Rust implementation in `crates/alpha-vision` backed by `crates/alpha-sys`.

### 1.2 `ThinkFlowLab/openSkydive` (commit `65e28b1`)
- **URL:** https://github.com/ThinkFlowLab/openSkydive
- **License:** `Apache-2.0` (compatible with ALPHA CODE).
- **Usage in ALPHA CODE:** Architectural reference only (remembered floating command bar placement, global summon shortcut concept, emergency Escape stop, arbiter/authorizer/confirmation separation). Clean-room implementation using native Win32 hotkeys in `crates/alpha-sys` and Tauri 2 secondary window management in `desktop/src-tauri`.

### 1.3 `Abhishek764/opensky` (v0.3.0, commit `108f434`)
- **URL:** https://github.com/Abhishek764/opensky
- **Copyright:** Copyright (c) 2026 Abhishek and OpenSky contributors.
- **License:** `MIT` (compatible with ALPHA CODE).
- **Usage in ALPHA CODE:** Architectural reference only (Windows UI Automation-first element inspection before falling back to vision coordinates, compact command bar / beacon / overlay / settings UX split). Implemented natively in Rust and React inside ALPHA CODE.

### 1.4 `suitedaces/computer-agent` (`taskhomie` v0.1.0, commit `92795e7`)
- **URL:** https://github.com/suitedaces/computer-agent
- **License:** **Non-standard modified Apache-2.0** (`Copyright (c) 2024 Ishan Nagpal`) containing work-for-hire assignment and an automatic perpetual, irrevocable, transferable, sublicensable derivative-work grant-back to the Original Rights Holder.
- **Compliance Boundary:** **NO code, styling, markup, prompts, shaders, or assets were copied or derived from `suitedaces/computer-agent`.** Only the high-level concept of distinguishing interactive foreground desktop control from isolated background execution was noted; ALPHA CODE's `Background` mode is independently engineered and honestly discloses capability limitations.

---

## 2. Clean-Room & Compliance Verification

- Zero files from `D:\alpha-tools\research-refs\` were copied into `D:\alpha-code-main\`.
- Zero new copyleft (GPL/LGPL/AGPL) dependencies or helpers were introduced.
- Zero new Cargo crates with unverified licenses were added for the hotkey listener or Vision bridge; Win32 FFI remains strictly confined to `crates/alpha-sys/src/windows_desktop.rs` using the workspace's existing `windows-sys` dependency.
