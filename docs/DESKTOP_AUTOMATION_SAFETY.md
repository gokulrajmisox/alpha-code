# Desktop Automation Safety Policy

ALPHA VISION enforces non-bypassable local safety controls inside `crates/alpha-vision` and `crates/alpha-sys`. Neither frontend components, LLM responses, nor MCP clients can override these safeguards.

---

## 1. Core Guarantees

1. **Single Authoritative Controller (`SafetyController`):** Every desktop action in `Act` mode passes through lease verification, halted-state checks, action budget limits, physical-takeover checks, sensitive-app blocking, stale-coordinate rejection, window-geometry matching, and destructive-action confirmation.
2. **Unforgeable Physical Confirmation (`PhysicalConfirmationGate`):** `PhysicalApprovalToken` can only be minted by explicit local human interaction (`vision_embedded_confirm` / `confirm_pending_physically`). Denying a ticket transitions the session to `PAUSED`.
3. **Immediate Human Takeover & Emergency Stop:**
   - Moving the physical mouse beyond the takeover delta or generating recent physical input pauses automation and calls `release_all_held_inputs()`.
   - Clicking **Take Control** pauses execution and releases all held modifier keys and mouse buttons.
   - Pressing **Esc** while `Act` mode is active (or double-`Esc` inside the safety controller) triggers `EMERGENCY_STOP` (`STOPPED`).
4. **Honest Background Execution:** `Background` mode refuses to move the physical foreground pointer or keyboard when isolated non-foreground control is unavailable on the host OS.
5. **HUD Exclusion & Privacy Masking:** Floating command bar and overlay windows request `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` on Windows. Privacy-excluded windows are redacted with solid obsidian pixels **before** PNG/JPEG encoding or model transmission.

---

## 2. Extended Risk Classification (`classify_action_risk`)

Actions are evaluated against both the target window title and action content:

| Risk Level | Triggers | Enforcement |
|---|---|---|
| **Critical** | Password/credential managers (`1password`, `bitwarden`, `keepass`, `keychain`), password/secret/API-key/token/credit-card fields, banks/checkout/billing/payment windows, `delete`/`remove`/`erase`/`wipe`/`rm -rf`/`del /f`/`drop table`/`mkfs`/`format `/`truncate `/`shutdown `, `publish`/`cargo publish`/`npm publish`, `pay`/`purchase`/`confirm order`/`transfer`/`buy now`, `send message`/`send email`, security tools (`regedit`, `secpol`, `firewall`) | Always requires explicit physical user confirmation — **even in `Trusted` profile**. Password field values are never read. |
| **High** | Window close (`Alt+F4`, `Close`), installers (`installer`, `setup`, `winget`, `choco`, `msiexec`), `install`/`uninstall`/`security`/`permission`/`settings`/`submit`/`send`/`reply`/`post`/`apply`/`deploy`/`git push`/`reg add`/`sudo `/`defender` | Requires approval in `ReadOnly` and `ApprovalRequired` profiles. |
| **Medium** | Routine click, move, drag, scroll, focus, clipboard write, general text input | Blocked in `ReadOnly`; allowed in `ApprovalRequired` and `Trusted` (still subject to lease, geometry, and takeover gates). |
| **Low** | Read-only wait, clipboard read (outside sensitive windows) | Allowed across profiles unless window matches sensitive policy. |

---

## 3. Permission Profiles

- **`read_only`**: Screen capture, OCR, accessibility inspection, and annotations only. All mutating desktop actions are blocked.
- **`approval_required` (default)**: Pauses for confirmation on `High` and `Critical` actions.
- **`trusted`**: Permits routine low/medium/high navigation, while still requiring physical confirmation for all `Critical` actions and preserving instant takeover/`Esc` stop.

---

## 4. Auditability & Credential Hygiene

- Every state transition, lease acquisition/release, confirmation prompt, approval/denial, pause, takeover, and emergency stop appends to the bounded in-memory audit log (`safety.audit_tail`), surfaced in **Desktop → Desktop action history**.
- API keys entered in **Settings** are stored write-only via OS credential vault (`keyring` / Windows Credential Manager) and never echoed back to the UI or written into logs.
