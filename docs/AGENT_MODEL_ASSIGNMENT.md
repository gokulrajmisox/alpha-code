# Agent Model Assignment

Per-agent worker model assignments reuse the existing `agent_profiles.rs` persistence (`<alpha_home>/desktop-agent-profiles.json`) and are surfaced directly inside the Chat Composer's **Orchestration** popover (`desktop/src/components/orchestration/OrchestrationPanel.tsx`).

## Assignment Modes

| Mode | Behavior |
| --- | --- |
| `single` | Every active worker inherits the Orchestrator Model & provider. |
| `per_agent` | Each enabled worker resolves its exact `provider` and `model` from its saved `AgentRoleProfile`. |
| `auto` | Opt-in explicit mode using configured role profiles (never silently overrides the user's explicit model choice with a hidden provider). |

## Workflow

1. Click **Orch** inside the Chat Composer toolbar.
2. Enable **Multi-agent ON**.
3. Pick an **Orchestrator model** (or leave on *Follow chat model*).
4. Pick a team preset (`Minimal`, `Standard`, or `Full`).
5. Uncheck any worker to skip it completely during execution (`disabled_agent_ids`).
6. Click any enabled worker's model chip to assign a distinct provider/model — this persists via `alphaIpc.saveAgentProfile` and automatically switches `assignment_mode` to `per_agent` if it was previously `single`.
7. Dispatch a prompt. `orchestrator-plan` and `orchestrator-synthesize` call the Orchestrator Model; each enabled worker calls its own assigned provider and model.
