# ALPHA VISION Computer-Use Architecture

ALPHA VISION extends the existing `alpha-vision` Rust crate and Tauri 2 desktop backend (`#![forbid(unsafe_code)]`) into a local-first, dual-model Windows 11 desktop intelligence runtime.

## Subsystem Map

| Layer | Module | Responsibility |
| --- | --- | --- |
| Local Runtime | `desktop/src-tauri/src/ollama_runtime.rs` | Ollama HTTP API (`/api/version`, `/api/tags`, `/api/ps`, `/api/chat`, `/api/generate`), loopback enforcement, VRAM/RAM telemetry, single-model swap |
| Autonomous Engine | `desktop/src-tauri/src/computer_use_agent.rs` | Observe → Reason → Safety Check → Act → Verify loop, app discovery, backend limits, pause/resume/cancel, task history |
| Perception & Grounding | `crates/alpha-vision/src/perception.rs` | Windows UI Automation (`PlatformAccessibilityInspector`), `PaddleOcrCliEngine`/`TesseractCliOcrEngine`/`AutoOcrEngine`, unified `element_id` model |
| Windows Capture & Control | `crates/alpha-vision/src/platform/windows.rs` & `crates/alpha-sys` | Multi-monitor GDI capture, `SendInput` mouse/drag/scroll/Unicode typing/key combos, window enumeration & focus, `WDA_EXCLUDEFROMCAPTURE` |
| Safety Gate | `crates/alpha-vision/src/safety.rs` & `computer_use.rs` | `SafetyController`, `PhysicalConfirmationGate`, risk classification, leases, sensitive-window policy, audit trail |
| Unified Voice + Text Session | `desktop/src-tauri/src/jarvis_session.rs`, `voice_engine.rs`, `voice_intent.rs` | Persistent `ALPHA` identity, push-to-talk, SAPI TTS, sentence-synced subtitles, deterministic voice interruption |
| Minimal UI | `desktop/src/components/vision/AlphaVisionWorkspace.tsx`, `JarvisPanel.tsx`, `JarvisCircle.tsx` | Monochrome floating circle, single Vision model trigger, live approval & Stop/Pause/Resume, collapsed Local Models drawer |
