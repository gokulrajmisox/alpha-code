# ALPHA VISION 2.0 — Repository Audit

**Date:** 2026-12-19
**Scope:** Existing `crates/alpha-vision`, `desktop/src-tauri/src/vision_bridge.rs`, `desktop/src-tauri/src/lib.rs`, `desktop/src/pages/VisionPage.tsx`, `desktop/src/components/shell/FloatingCommandBar.tsx`, `desktop/src/components/brand/AlphaMark.tsx`, `desktop/src/components/studio/VisionModeSelector.tsx`, `desktop/src/components/react-bits/AgentGate.tsx`, and `voice_engine.rs` / `voice_intent.rs`.

## 1. Feature Inventory & Classification

| Capability | Module(s) | Status | Notes |
|---|---|---|---|
| Win32 multi-monitor enumeration & DPI scaling | `crates/alpha-vision/src/platform/windows.rs` + `alpha-sys` | **Implemented** | Real Win32 monitor bounds, work areas, scale factors |
| Change-gated screen capture & HUD exclusion (`WDA_EXCLUDEFROMCAPTURE`) | `capture.rs`, `vision_bridge.rs` | **Implemented** | Real PNG frames, `changed` gating, `orig_width`/`scale_x` |
| Window enumeration & window-specific capture IPC | `platform/windows.rs`, `vision_bridge.rs` | **Partially implemented** | Backend `list_windows()` and `CaptureTarget::WindowTitle` exist; not exposed as dedicated Tauri IPC commands for UI window-focused observation |
| In-memory screenshot history & before/after comparison | `perception.rs` (`FrameHistoryRing`), `VisionPage.tsx` | **Partially implemented** | Metadata ring exists; PNG frame snapshots are not retained for UI filmstrip or before/after comparison |
| OCR (`PaddleOcrCliEngine` / `TesseractCliOcrEngine` auto-fallback) | `perception.rs` | **Implemented** | Local CLI engines; reports honest `unavailable` when missing |
| Windows UI Automation accessibility tree extraction | `perception.rs` (`PlatformAccessibilityInspector`) | **Implemented** | PowerShell UIA bridge extracting control types, names, automation IDs, rects |
| UI understanding & target grounding | `perception.rs`, `computer_use.rs` (`ground_element_by_label`) | **Partially implemented** | Single best-match lookup exists; missing ranked candidates, confidence scoring, ambiguity detection, and UI target-freshness verification IPC |
| Vision LLM multimodal screen analysis | `vision_bridge.rs`, `provider_adapter.rs` | **Missing in desktop bridge** | `provider_adapter.rs` has text chat; no IPC validates vision capability against the selected provider/model and sends real PNG frames for VQA |
| Four operating modes (`GUIDE`, `DRY_RUN`, `ACT`, `BACKGROUND`) | `computer_use.rs`, `vision_bridge.rs` | **Implemented** | `GUIDE` is read-only; `DRY_RUN` stores pending plans; `ACT` runs through `SafetyController`; `BACKGROUND` honestly reports `background_unavailable` on Windows desktop GDI |
| Safety controller, physical takeover pause & `Esc` emergency stop | `safety.rs`, `vision_bridge.rs`, `alpha-sys` | **Implemented** | Global hotkeys (`Ctrl+Shift+Space`, `Ctrl+Alt+Space`, `Esc`), `PhysicalConfirmationGate`, `PermissionProfile` |
| Voice input/output (`Whisper`/`Piper`/Windows SAPI/PTT/wake-word) | `voice_engine.rs`, `voice_intent.rs` | **Implemented** | Local-first privacy gating; opt-in mic & wake-word; stop/cancel voice intents |
| Floating command bar (`Ctrl+Shift+Space`) | `FloatingCommandBar.tsx`, `vision_bridge.rs` | **Implemented** | Native frameless always-on-top Tauri window, persisted coordinates, HUD excluded |
| Persistent execution timeline (search/filter/export) | `safety.rs` (`audit_tail`), `VisionPage.tsx` | **Partially implemented** | In-memory safety audit ring only; no persistent JSON/DB desktop timeline with search, filter, or report export |
| JARVIS-inspired optical workspace UI (`AlphaVisionWorkspace`, core, zoom/compare/annotations, contextual panel) | `VisionPage.tsx` | **Partially implemented / Redesign needed** | Current page is a traditional 12-column dashboard form with a basic static image box and collapsible accordions |
| React Bits reuse (`AgentGate`, `LatticeLoader`, `VisionModeSelector`) | `desktop/src/components/react-bits/` | **Implemented** | All three exist with monochrome styling, `disabled` guards, and reduced-motion support |

## 2. Key Architectural Findings

1. **Preserve working runtime:** Keep `Arc<AlphaVisionRuntime>` inside `AppState` (`#![forbid(unsafe_code)]` preserved in `desktop/src-tauri`; Win32 FFI stays exclusively in `crates/alpha-sys`).
2. **Existing contracts stay intact:** All existing `vision_*` Tauri IPC commands remain backwards-compatible. ALPHA VISION 2.0 adds targeted commands (`vision_list_windows`, `vision_frame_history`, `vision_clear_frame_history`, `vision_ground_target`, `vision_analyze_screen`, `vision_get_timeline`, `vision_clear_timeline`, `vision_list_vision_models`) and structured `alpha://vision-event` stage updates.
3. **No fake intelligence or background claims:** `AlphaIntelligenceCore` must strictly reflect real backend `SafetySnapshot` + active task/voice states. `BACKGROUND` mode must continue disclosing honest Win32 foreground limitations. Vision analysis must verify `capabilities.vision` honestly and explain when a selected text-only model cannot inspect images.
4. **Strict monochrome identity:** Remove any residual blue accent usage in `VisionPage` and new ALPHA VISION 2.0 components; use only deep black, graphite, charcoal, neutral silver, white typography, and restrained state indicators (`#FFFFFF`/`#A1A1AA` for neutral/active, muted amber/red solely for approval/warning/error states).
