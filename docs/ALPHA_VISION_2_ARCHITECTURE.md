# ALPHA VISION 2.0 — Perception, Computer-Use & Verification Architecture

**Crate:** `crates/alpha-vision` (`#![forbid(unsafe_code)]`)  
**Prior Baseline:** `docs/ALPHA_VISION_ARCHITECTURE_AND_LICENSING.md`

---

## 1. Architecture Overview

```mermaid
flowchart TB
  TASK["VisionTaskRequest (objective, target_app, permitted_actions, expected_result)"] --> LOOP["ObservePlanActVerifyEngine"]
  LOOP --> OBS["1. Observe (CaptureManager + FrameHistoryRing)"]
  OBS --> OCR["TesseractCliOcrEngine (TSV boxes + confidence)"]
  OBS --> A11Y["PlatformAccessibilityInspector (Windows UIA PowerShell / honest stub elsewhere)"]
  OCR --> UI["2. Understand (UiUnderstandingEngine)"]
  A11Y --> UI
  UI --> PLAN["3. Plan & Ground (accessibility-first, OCR-fallback)"]
  PLAN --> RISK["4. Validate (RiskLevel + PermissionProfile)"]
  RISK --> SAFE["5. SafetyController + PhysicalApprovalToken"]
  SAFE --> ACT["6. Execute (DesktopBackend)"]
  ACT --> OBS2["7. Observe Again & Compute Pixel Diff"]
  OBS2 --> VER["8. Verify (diff, window delta, unexpected ErrorDialog detection)"]
```

---

## 2. Perception Adapters (`crates/alpha-vision/src/perception.rs`)

- **Screen Capture:** Existing `CaptureManager` + Win32 GDI (`WDA_EXCLUDEFROMCAPTURE`) + Linux X11/Wayland + macOS + `MockDesktopBackend`. Upgraded with `FrameHistoryRing` (bounded 24-entry metadata ring) and target-aware `POST /api/observe` (`primary_monitor`, `active_window`, `virtual_desktop`, `monitor`, `window`).
- **OCR (`OcrEngine`):** `TesseractCliOcrEngine` invokes local `tesseract <tmp> stdout tsv`, parses word bounding boxes, confidence `[0..1]`, and line groups, and deletes temporary files immediately. When `tesseract` is not installed on `PATH`, it reports `available: false` honestly.
- **Accessibility (`AccessibilityInspector`):** `PlatformAccessibilityInspector` executes a bounded, read-only Windows UI Automation (`System.Windows.Automation`) probe on Windows without introducing `unsafe` COM code inside `alpha-vision`. On Linux/macOS it honestly reports `available: false` until AT-SPI / AX adapters are wired.
- **UI Understanding (`UiUnderstandingEngine`):** Classifies `Button`, `TextInput`, `Menu`, `Dialog`, `ErrorDialog`, `Tab`, `List`, `Table`, `Toolbar`, `Browser`, `Terminal`, `IdePanel`, and `Text` strictly from real accessibility nodes, window metadata, and OCR blocks.

---

## 3. Computer-Use & Safety Policy (`crates/alpha-vision/src/computer_use.rs`)

### Risk Classification Matrix

| Risk Level | Examples | `ReadOnly` | `ApprovalRequired` | `Trusted` |
|---|---|---|---|---|
| `Low` | Clipboard read, wait, screen observation | Allowed | Allowed | Allowed |
| `Medium` | Focus window, scroll, non-destructive click/type | Blocked | Allowed | Allowed |
| `High` | Window close, `Alt+F4`, app installers, `git push`, `settings` clicks | Blocked | Approval required | Allowed |
| `Critical` | Credential managers (`1Password`, `Bitwarden`, `KeePass`), `rm -rf`, `del /f`, `drop table`, `publish`, `Delete` keys | Blocked | **Physical approval always required** | **Physical approval always required** |

### Application Adapters

`detect_app_adapter` identifies `Browser`, `VsCode`, `Terminal`, `FileExplorer`, `GitClient`, and `Generic`, attaching `recommended_interaction_strategy` so agents prefer structured APIs/CLI/accessibility interfaces over blind pixel clicking.

### Grounding & Verification

- `ground_element_by_label` prefers exact accessibility match, then substring accessibility match, then OCR fallback. If an element cannot be grounded, execution stops (`blocked`) instead of guessing coordinates.
- `compute_frame_diff_ratio` computes normalized before/after byte differences from real captured frames.
- Unexpected `ErrorDialog` elements fail verification (`verification_failed`) and stop the workflow immediately.

---

## 4. REST API Additions (`crates/alpha-vision/src/ui_server.rs`)

| Endpoint | Purpose |
|---|---|
| `GET /api/perception` | Run observation + OCR + accessibility + UI understanding |
| `GET /api/frames` | Bounded frame history metadata |
| `GET /api/audit` | Safety audit tail |
| `POST /api/policy` | Set `permission_profile` (`read_only`, `approval_required`, `trusted`) and `local_only` |
| `POST /api/verify-task` | Execute a `VisionTaskRequest` through `ObservePlanActVerifyEngine` |
| `POST /api/observe` | Extended to accept `target` and `target_id` |
| `POST /api/voice` | Fixed to return actual `runtime.status().voice.mic_streaming` and `voice_mode` |

---

## 5. Verification Status

- Unit/integration tests in `crates/alpha-vision/tests/vision_v2_tests.rs` **PASS** on Linux using `MockDesktopBackend` and static OCR/A11y fixtures.
- Live Windows UI Automation PowerShell probe, Win32 `SendInput`, and live `tesseract` binary execution are **IMPLEMENTED BUT UNVERIFIED** on this Linux VM (require native Windows / installed `tesseract`).
