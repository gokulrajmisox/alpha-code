# ALPHA CODE Architecture

This document describes the **actual verified architecture** of the
`alpha-code` Rust workspace (`version = "1.10.0"`, `edition = "2024"`). For
deep-dive subsystem references, see [SERVER_ARCHITECTURE.md](SERVER_ARCHITECTURE.md),
[SWARM_ARCHITECTURE.md](SWARM_ARCHITECTURE.md), [HARNESS.md](HARNESS.md),
[MCP_REMOTE.md](MCP_REMOTE.md), and
[ALPHA_VISION_ARCHITECTURE_AND_LICENSING.md](ALPHA_VISION_ARCHITECTURE_AND_LICENSING.md).

## Workspace Structure

The root `Cargo.toml` declares **99 workspace members**:

- Root crate (`src/`): `alpha-code` library + binaries (`alpha`, `alpha-harness`, `test_api`, plus `dev-bins` benchmarks: `session_memory_bench`, `memory_recall_bench`, `mermaid_side_panel_probe`, `tui_bench`).
- **Compilation spine** (layered to keep incremental rebuilds fast):
  - `crates/alpha-base` — sessions, persistence, config, usage, memory, MCP client, provider registry.
  - `crates/alpha-app-core` — agent loop, tool registry, daemon server, swarm engines, serverless client.
  - `crates/alpha-tui` — terminal UI, swarm widgets, replay, video export.
  - `src/` — `clap` CLI parsing, dispatch, and startup wiring.
- **Swarm & orchestration crates:** `alpha-swarm-core`, `alpha-plan`, `alpha-agent-runtime`, `alpha-protocol`, `alpha-task-types`, `alpha-todo-policy`.
- **Desktop & vision crates:** `alpha-sys` (sole `unsafe` OS FFI crate), `alpha-vision` (`#![forbid(unsafe_code)]`), `alpha-voice`, `alpha-companion`, `alpha-desktop-open`.
- **Provider crates:** `alpha-provider-core`, `alpha-provider-metadata`, `alpha-provider-env`, `alpha-provider-doctor`, and per-provider/runtime crates (`anthropic`, `openai`, `gemini`, `bedrock`, `copilot`, `openrouter`, `antigravity`, `cursor-runtime`, `grok-build-runtime`).
- **Presentation crates:** `alpha-tui-*`, `alpha-render-core`, and `[patch.crates-io]` forks `vendor/ratatui-alpha/{ratatui-core,ratatui-widgets}`.
- **SDK & API crates:** `alpha-harness-api`, `alpha-harness-api-server` (Unix), `alpha-sdk`, plus `sdk/typescript` (`@alpha-code/sdk`).
- **Standalone / excluded crates:** `crates/alpha-gpui-components` (separate `[workspace]`), `packaging/crates-io-placeholder` (separate `[workspace]`), `vendor/mermaid-rs-renderer`, `vendor/agentgrep`.

---

## 1. Overall System Architecture

```mermaid
flowchart TB
    subgraph Clients["Client Surfaces"]
        TUI["Interactive TUI<br/>(crates/alpha-tui)"]
        CLI["Headless CLI<br/>(alpha run / commands)"]
        SDK["TypeScript SDK<br/>(alpha api-bridge, Unix)"]
        ExtMCP["External MCP Host<br/>(alpha vision mcp)"]
    end

    subgraph Daemon["Single-Daemon Runtime (alpha serve)"]
        IPC["Local IPC Transport<br/>(crates/alpha-transport)"]
        State["Server State & Sessions<br/>(server/state.rs, headless.rs)"]
        Swarm["Swarm & Engine Bridges<br/>(orchestrator, comm_engine,<br/>collab_engine, quality_engine, resilience)"]
        Tools["Tool Registry<br/>(crates/alpha-app-core/src/tool)"]
        McpPool["Shared MCP Pool<br/>(crates/alpha-base/src/mcp)"]
    end

    subgraph Vision["ALPHA VISION (crates/alpha-vision)"]
        Safety["SafetyController & Lease<br/>(safety.rs)"]
        Capture["CaptureManager<br/>(capture.rs)"]
        VUI["Vision Web Console<br/>(ui_server.rs)"]
        VProv["VisionModelRouter<br/>(providers.rs)"]
    end

    subgraph Backends["External & OS Boundaries"]
        LLM["Model Providers<br/>(crates/alpha-provider-*)"]
        Sys["OS FFI Boundary<br/>(crates/alpha-sys)"]
        Disk["~/.alpha/ Storage<br/>(crates/alpha-storage)"]
    end

    TUI --> IPC
    CLI --> IPC
    SDK --> IPC
    IPC --> State
    State --> Swarm
    State --> Tools
    State --> McpPool
    State --> LLM
    State --> Disk
    Tools --> Sys
    Tools --> Safety
    ExtMCP --> Safety
    VUI --> Safety
    Safety --> Capture
    Capture --> Sys
    VProv --> LLM
```

---

## 2. Application Lifecycle (Spawn, Connect & Hot Reload)

```mermaid
sequenceDiagram
    participant User as User / CLI
    participant Client as alpha Client
    participant Reg as ~/.alpha/servers.json
    participant Daemon as alpha serve Daemon

    User->>Client: Run alpha
    Client->>Reg: Check active server socket / pipe
    alt Daemon not running
        Client->>Daemon: Spawn detached alpha serve
        Daemon->>Reg: Register server name & endpoint
        Daemon-->>Client: Socket / named pipe ready
    end
    Client->>Daemon: Connect & attach/create session
    Daemon-->>Client: Stream ServerEvent frames

    Note over Client,Daemon: Upgrade / Hot Reload (/reload or alpha server reload)
    User->>Daemon: Request reload
    Daemon->>Daemon: Persist reload state & hand off live sessions
    Daemon->>Daemon: Exec replacement binary
    Daemon-->>Client: Disconnect with reload signal
    Client->>Daemon: Auto-reconnect & resume live session
```

---

## 3. Agent Execution Lifecycle

```mermaid
stateDiagram-v2
    [*] --> Ready: Session created / revived
    Ready --> Prompting: User prompt or Wake DM
    Prompting --> Streaming: Provider request & stream
    Streaming --> ToolCall: Model emits tool call
    ToolCall --> SafePoint: Tool completes
    SafePoint --> Streaming: Return tool result
    SafePoint --> DrainQueue: Drain SoftInterruptQueue
    DrainQueue --> Streaming: Inject non-cancelling notice
    Streaming --> Cancelling: Esc / Ctrl+C / InterruptSignal
    Cancelling --> Ready: Epoch-guarded reset
    Streaming --> Done: Turn complete
    Done --> Reporting: Worker forwards tail to coordinator
    Reporting --> Ready
```

`InterruptSignal` in `crates/alpha-agent-runtime` uses a monotonic epoch counter
so deferred resets never clear a concurrent user cancellation. `SoftInterruptQueue`
delivers peer messages and file-activity notices at safe turn boundaries
without aborting in-flight tool execution.

---

## 4. Task Scheduling (`VersionedPlan` & `AdaptiveScheduler`)

```mermaid
flowchart LR
    Goal["User Goal"] --> Decomp["decompose_task<br/>(alpha-plan)"]
    Decomp --> DAG["VersionedPlan<br/>(max 1024 items, CAS version)"]
    DAG --> Cycle["cycle_item_ids()<br/>Reject cyclic blocked_by"]
    Cycle --> Ready["Ready Queue<br/>(deps satisfied, priority ranked)"]
    Ready --> Match["AdaptiveScheduler::schedule_wave<br/>(capability & load matching)"]
    Match --> Assign["Single-Coordinator Mutation<br/>(server/comm_plan.rs & comm_control.rs)"]
    Assign --> Workers["Supervised Workers<br/>(AgentSupervisor heartbeats & budgets)"]
    Workers --> Gate["QualityEngine Gate<br/>(independent verification)"]
    Gate -->|Pass| Completed["Task Completed"]
    Gate -->|Fail| Corrective["Inject Corrective Tasks"]
    Corrective --> DAG
```

Legacy `swarm-deep` was removed as documented in
[SWARM_ARCHITECTURE.md](SWARM_ARCHITECTURE.md). Root-only spawning enforces
one-level fan-out by default while `server/orchestrator.rs` bridges live swarm
state to `AdaptiveScheduler` and `AgentSupervisor`.

---

## 5. Provider Communication & Discovery

```mermaid
flowchart TB
    Call["Agent Turn / alpha provider-doctor"] --> Router["Provider Registry & Account Router"]
    Router --> Cache["Endpoint-Scoped Model Cache"]
    Cache -->|Fresh & not forced| Models["Resolved Model Route"]
    Cache -->|Stale or explicit refresh| Fetch["Live Provider Catalog API"]
    Fetch -->|OK| Update["Persist Cache & Publish ModelsUpdated"]
    Fetch -->|Network / Auth / Parse Error| Fallback["Keep Last-Good Cache<br/>or Offline Fallback Array"]
    Update --> Models
    Fallback --> Models
    Models --> Transport["HTTP SSE / WebSocket / SDK Runtime"]
    Transport --> Ext["Anthropic / OpenAI / Gemini / Bedrock /<br/>Copilot / OpenRouter / Ollama / Custom"]
```

Static model arrays act strictly as offline fallbacks, never release
allowlists, per the invariant in [AGENTS.md](../AGENTS.md).

---

## 6. Security Boundaries

```mermaid
flowchart TB
    subgraph Untrusted["External Inputs & Remote Endpoints"]
        ModelOut["LLM Tool Requests"]
        MCPIn["External MCP Client (stdio)"]
        RemoteMCP["Configured Remote MCP Servers"]
    end

    subgraph Policy["Enforcement Layers"]
        Risk["alpha-command-risk / Destructive Gate"]
        SC["alpha-vision SafetyController<br/>(State Machine + PhysicalApprovalToken)"]
        EnvIso["SetSessionEnv<br/>(Subprocess Env Isolation, NOT a Sandbox)"]
        CodeMode["alpha-codemode QuickJS<br/>(Platform-Gated)"]
        Loopback["VisionModelRouter local_only Check"]
    end

    subgraph Privileged["Trusted Local Resources"]
        OS["crates/alpha-sys<br/>(Sole Unsafe FFI Crate)"]
        Secrets["~/.alpha/ Auth & Keys<br/>(POSIX perms / Windows ACLs)"]
        FS["User Workspace & Git Repo"]
    end

    ModelOut --> Risk --> FS
    ModelOut --> EnvIso --> OS
    ModelOut --> CodeMode
    ModelOut --> SC
    MCPIn --> SC
    SC -->|Approval + Fresh Geometry| OS
    SC -.->|E-Stop / Physical Input| SC
    RemoteMCP -.->|User-configured trust| Policy
    Loopback --> OS
    Secrets --> OS
```

---

## 7. Data Persistence

```mermaid
flowchart LR
    Config["~/.alpha/config.toml<br/>./.alpha/ overrides"] --> Loader["alpha-config-types<br/>+ alpha-env overlay"]
    Sessions["Active Sessions"] --> Atomic["alpha-storage<br/>Atomic Temp-Write + Rename"]
    Swarms["Swarm State & Plans"] --> Lock["Per-Swarm File Locks<br/>(swarm_persistence.rs)"]
    Lock --> Snap["~/.alpha/state/swarm/swarm-id.json<br/>(7-day dormant GC)"]
    Atomic --> SessDir["Session JSON & Leases"]
    Ephemeral["SetSessionEnv Map"] -.->|NOT persisted| DiskNone["Cleared on daemon restart"]
```

---

## 8. Error Handling & Recovery

```mermaid
flowchart TD
    Err["Failure / Stall / Crash"] --> Kind{"Failure Type"}
    Kind -->|Worker silent| WD["swarm_watchdog.rs<br/>Notify owner once per episode<br/>+ optional soft nudge"]
    Kind -->|Assignee dead| Salvage["salvage_plan_assignments_of<br/>Requeue up to MAX_DEAD_ASSIGNEE_RECLAIMS"]
    Kind -->|Transient task error| Backoff["resilience.rs<br/>Exponential Backoff + Jitter"]
    Backoff -->|Retries exhausted| DLQ["Dead-Letter Queue"]
    Kind -->|Daemon reload / upgrade| Reload["reload_recovery.rs<br/>Resume from durable snapshot"]
    Kind -->|Desktop takeover / Esc| EStop["alpha-vision SafetyController<br/>release_all_inputs() -> PAUSED/STOPPED"]
    Kind -->|Provider / catalog error| KeepGood["Preserve last-good catalog<br/>or surface redacted error"]
```

---

## Key Technical Decisions & Trade-Offs

| Decision | Benefit | Trade-Off |
| --- | --- | --- |
| Single daemon + thin clients | Shared MCP pool, low per-worker RAM, reload continuity | Daemon crash affects attached clients until auto-reconnect/recovery |
| Layered crate spine (`base` -> `app-core` -> `tui`) | Faster incremental Rust rebuilds across 99 workspace members | More crate boundaries and explicit type re-exports |
| `alpha-sys` as sole `unsafe` crate | Narrow, auditable OS FFI surface enforced by CI | Cross-platform primitives must be wrapped explicitly |
| In-tree `vendor/ratatui-alpha` fork | Reduced per-frame CPU overhead on hot TUI paths | Requires rebasing divergences marked `// ratatui-alpha:` |
| `alpha-env` in-process overlay | Avoids unsafe `std::env::set_var` races in Rust 2024 | Only applies inside `alpha` and subprocesses spawned via `alpha_env::command` |
| Static `opt-level = 3` for heavy third-party crates in dev | Smooth TUI rendering and JSON parsing during dev/selfdev | One-time longer initial dev compile |
| `Cargo.toml` allocator options (default counting vs `jemalloc`) | Per-turn RAM attribution by default; optional `jemalloc` arena tuning | Two allocator modes to test |
