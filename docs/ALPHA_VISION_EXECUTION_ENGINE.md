# ALPHA VISION Execution Engine

`desktop/src-tauri/src/computer_use_agent.rs` implements the deterministic **Observe → Visual Understand → Reason → Safety Check → Act → Verify** loop.

## Loop Flow

1. Acquire exclusive desktop control lease (`vision.runtime.acquire_lease`).
2. Plan 2–5 numbered steps via Reasoning model (`qwen3.5:2b`).
3. On each iteration:
   - Check cancellation, pause (`Notify`), and max wall-clock duration.
   - Capture `UnifiedObservation` (screenshot + UIA + OCR + windows).
   - Call Vision model (`qwen3-vl:2b`) **only when frame changed**.
   - Call Reasoning model (`qwen3.5:2b`) for one strict JSON `PlannedAction`.
   - Enforce repeated-action loop guard (3 identical actions → halt).
   - Run Safety Gate; pause into `waiting_approval` for High/Critical actions.
   - Execute real OS input (or validate only when `dry_run: true`).
   - Capture post-action screenshot and compute real `compute_frame_diff_ratio`.
4. Emit `alpha://computer-use-event` with `execution_id`, `conversation_id`, and readable activity label.
5. Persist task record & action audit history atomically to `<alpha_home>/vision-computer-use-history.json`.

## Backend-Enforced Limits

- `max_iterations`: `25`
- `max_tool_calls`: `50`
- `max_duration_secs`: `600` (10 min)
- `max_retries`: `2`
- `MAX_IDENTICAL_ACTIONS`: `3`
