# ALPHA CODE — Interaction Test Report

**Date:** 2026-12-19  
**Harness:** Native Windows WebView2 CDP (`suite_studio_e2e.mjs`) against optimized release binary `alpha-code-desktop.exe` with isolated loopback OpenAI-compatible mock server (60 discovered models).

| Interaction | Expected | Actual Result | Status |
| --- | --- | --- | --- |
| Dual-brand header & monochrome | `ALPHA CODE` & `ALPHA VISION` visible, `backdropFilter: "none"`, `0` blue buttons | `hasAlphaCode: true`, `hasAlphaVision: true`, `backdropFilter: "none"`, `blueButtons: 0` | `PASS` |
| Spatial `ModelSelector` expansion | Origin anchored to trigger button rect, live discovery of 60 models, virtualized listbox | `transformOrigin: "560px 100%"`, `hasVirtualContainer: true`, `filteredOpts: ["studio-model-42"]`, `selectedLabel: "studio-model-42"` | `PASS` |
| `ModelSelector` recent models | Reopening selector surfaces recently chosen model | `hasRecent: true` | `PASS` |
| `PromptComposer` streaming & code card | Submit streams SSE deltas, renders markdown code block + Copy button, clears Stop | `hasCodeCard: true`, reached `COMPLETED`, Stop cleared | `PASS` |
| `PromptComposer` mid-stream Stop | Clicking Stop halts slow SSE stream cleanly | Reached `CANCELLED`, Stop cleared | `PASS` |
| Responsive resize (`1024×680`, `1280×720`, `1440×900`) | Zero horizontal overflow and zero overlapping composer toolbar buttons | `overflowX: false`, `overlap: false` at all 3 sizes | `PASS` |
| `AgentComposer` CRUD & secret guard | Add `+ Reviewer`, save to JSON, reject `hf_` token in `api_key_ref` | `profileCount: 7`, `rejectedHfTokenInKeyRef: true` | `PASS` |
| `VisionModeSelector` & `VisionPage` | `type-page` heading (`>=24px`), `<Select>` chevron, 4-mode radiogroup, honest `background_unavailable` | `headingFontSize: "26.88px"`, `monitorHasChevron: true`, `clickedBg: true`, `backgroundStatus: "background_unavailable"` | `PASS` |
| Real desktop screen capture | Capture `primary` monitor via `vision_capture_gated` | `1920×1080` captured in `165 ms` | `PASS` |
| Settings monochrome copy | No `"electric blue"` copy anywhere in `desktop/src/` | `settingsHasBlueCopy: false`, repo scan `MATCH_COUNT=0` | `PASS` |
| Light theme toggle | Background switches cleanly to `#FFFFFF` | `lightBg: "rgb(255, 255, 255)"` | `PASS` |
| Console / JS exceptions / stderr | Zero errors, zero exceptions, zero stderr | `consoleErrors: []`, `exceptions: []`, `STDERR_LEN=0` | `PASS` |
| Drag-and-drop file upload / live mic PTT hardware capture | Real OS drag event & physical mic recording | Not automated in headless CDP run (`NOT TESTED`) | `NOT TESTED` |
| `prefers-reduced-motion` OS emulation | Motion degrades to instant transitions | Verified in code (`useReducedMotion()` + CSS `@media (prefers-reduced-motion: reduce)`); OS-level toggle not automated here | `NOT TESTED` |
