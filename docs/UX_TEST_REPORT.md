# UX & ALPHA VISION Verification Report

All checks below were executed directly on Windows (`stable-x86_64-pc-windows-gnullvm`) against the live release binary (`desktop/src-tauri/target/release/alpha-code-desktop.exe`) inside an isolated temporary `ALPHA_HOME` and `WEBVIEW2_USER_DATA_FOLDER`. User data under `~/.alpha` was never touched.

---

## 1. Automated Build & Unit Test Matrix

| Suite | Command | Result |
|---|---|---|
| `alpha-memory` tests | `cargo test --offline --config "build.rustc-wrapper=''" -p alpha-memory` | **Pass** — `7 passed; 0 failed` (`executions` + `memory_integration_tests`) |
| `alpha-vision` tests | `cargo test --offline --config "build.rustc-wrapper=''" -p alpha-vision` | **Pass** — `19 passed; 0 failed; 1 ignored` (live PaddleOCR binary test ignored) |
| `desktop/src-tauri` lib tests | `cargo test --offline --config "build.rustc-wrapper=''" --manifest-path desktop/src-tauri/Cargo.toml --lib` | **Pass** — `56 passed; 0 failed` (lifecycle, MCP, daemon Named Pipe, Vision bridge, model discovery, voice engine & intent) |
| Zero-blue source audit | `Select-String` over `desktop/src/**/*.{css,ts,tsx}` | **Pass** — `BLUE_MATCH_COUNT=0` |
| TypeScript & Vite build | `npm run typecheck && npm run build` (`desktop/`) | **Pass** — `0` errors (`built in 12.63s`) |
| Release Tauri binary | `cargo build --offline --release --config "build.rustc-wrapper=''" --manifest-path desktop/src-tauri/Cargo.toml --features tauri/custom-protocol` | **Pass** — `RELEASE_FINAL_RC=0` (3 non-blocking `dead_code` warnings) |

---

## 2. Live Native Windows WebView2 E2E (`suite_monochrome_voice_e2e.mjs`)

- **Command exit:** `E2E_RC=0`, `STDERR_LEN=0`, `consoleErrors: []`, `exceptions: []`.

| Scenario | Verified Evidence | Status |
|---|---|---|
| Floating dual-brand header | `hasHeader: true`, `productButtons: ["ALPHA CODE","ALPHA VISION"]`, `navLabels: ["Home","Projects","Agents","Desktop"]` | **Pass** |
| Dark theme monochrome tokens | `darkAccent: "#f4f4f2"`, `darkFocus: "0 0 0 2px #08090b, 0 0 0 3.5px #d4d6dc"`, `noBlueAccent: true` | **Pass** |
| Light theme monochrome tokens | `accent: "#141416"`, `ink: "#fff"` | **Pass** |
| Home heading & 4 quick actions | `homeHeading: "What would you like to accomplish?"` | **Pass** |
| Chat composer + code card + completion | `chatAndCodeBlockOk: true` (rendered `fn ok() -> bool { true }`, `Copy` button present, `COMPLETED`, Stop cleared) | **Pass** |
| Streaming Stop / Cancel | `stopClearedAndCancelled: true` (`CANCELLED` persisted, Run/Send restored) | **Pass** |
| Multi-monitor & DPI enumeration | `monitorsCount: 1` | **Pass** |
| Change-gated desktop capture | `captureOk: true` | **Pass** |
| Guide mode (zero input) | `guideZeroActions: true` | **Pass** |
| Dry Run plan + destructive flagging | `dryRunFlagged: true` (`requires_any_confirmation: true`) | **Pass** |
| Background honesty disclosure | `backgroundHonest: true` (`status: "background_unavailable"`, 0 actions) | **Pass** |
| Take Control pause | `takeControlPaused: true` (`state: "PAUSED"`) | **Pass** |
| Emergency Stop & Reset | `stopTriggered: true` (`STOPPED`), `resetIdle: true` (`IDLE`) | **Pass** |
| Desktop view navigation | `visionPageOk: true` (`ALPHA VISION` wordmark + `Voice command` rendered) | **Pass** |
| Live model discovery (HF Router schema) | `modelDiscoveryCount: 1` (loopback `/v1/models`) | **Pass** |

---

## 3. Remaining Known Limitations

- **Live cloud providers / Ollama / Tesseract / Whisper CLI / Piper CLI** were not exercised with live external credentials or binaries in this session; loopback OpenAI SSE + `/v1/models` and native Windows SAPI + `cpal` device discovery were verified directly.
- **Physical GUI mouse/keyboard actuation** (`Act` mode clicking real apps) was verified through unit/mock safety-gate tests (`MockDesktopBackend`) rather than moving the host cursor during automated CI/E2E.
- **NSIS installer** currently installed on the machine has not yet been overwritten with this new release build.
- **Code warnings:** 3 non-blocking `dead_code` warnings exist in `desktop/src-tauri` (`ExecutionManager` test helpers, `FinishReason::label`, `strip_wake_phrase`).
