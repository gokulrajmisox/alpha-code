# Project → Product Autonomous Engineering Lifecycle

**Crate:** `crates/alpha-product` (`#![forbid(unsafe_code)]`)  
**Persistence:** `<ALPHA_HOME>/product/<project_id>.json` (atomic temp-rename writes, BOM-safe reads)

---

## 1. End-to-End Lifecycle

```mermaid
flowchart LR
  INTAKE["Intake (Existing Repo / Local Project / Idea / Modernization)"] --> DISC["Project Discovery"]
  DISC --> DEF["Product Definition (fact vs proposed)"]
  DISC --> ARCH["Architecture & Debt Report"]
  DISC --> RM["Dependency-Aware 9-Track Roadmap"]
  RM --> DAG["alpha_plan::VersionedPlan DAG"]
  DAG --> GATES["10 Mandatory Quality Gates"]
  GATES --> DOCS["Grounded Documentation Drafts"]
  DOCS --> REL["Release Readiness + SHA-256 Checksums + Human Sign-Off"]
```

---

## 2. Core Principles Enforced in Code

1. **Provenance separation (`EvidenceSource`):** Every statement in `ProductDefinitionDocument` and `ArchitectureReport` is explicitly tagged `RepositoryFact { path, line, excerpt }` or `ProposedImprovement { rationale }`.
2. **Real manifest inspection (`discovery.rs`):** Reads `Cargo.toml` and `package.json` contents for versions, build/test scripts, frameworks, entry points, API/IPC files, schemas, auth files, CI/packaging configs, licenses, and explicit `TODO`/`FIXME`/`unimplemented!` markers.
3. **No invented delivery dates (`intelligence.rs`):** Roadmap items express priority (`1..=5`), complexity (`Small`/`Medium`/`Large`/`ExtraLarge`), dependencies, and `file_scope` — never fabricated calendar dates.
4. **Conflict & cycle detection (`roadmap.rs`):** 3-color DFS detects dependency cycles; pairwise comparison detects overlapping `file_scope` entries between unordered parallel items.
5. **10-Gate Definition of Done (`roadmap.rs`):** `RequirementsReview`, `ArchitectureReview`, `Implementation`, `CompileAndTypeCheck`, `UnitTests`, `IntegrationTests`, `SecurityChecks`, `UxVerification`, `CodeReview`, `AcceptanceCriteria`. Marking a gate `Passed` requires non-empty `evidence`; an item only transitions to `Completed` when all 10 gates are `Passed` or `SkippedNotApplicable`.
6. **Grounded docs (`docs_gen.rs`):** Generates draft `README`, `ARCHITECTURE`, `QUICK_START`, `API_REFERENCE`, `SECURITY`, and `RELEASE_NOTES` citing discovered files and preserving license notices.
7. **Human-gated release (`release.rs`):** Computes real SHA-256 checksums of artifacts and checks manifest/build/test/LICENSE/README/signing/gate blockers. `requires_human_approval` is unconditionally `true`.
8. **Transparent health metrics (`health.rs`):** Every metric reports `numerator`, `denominator`, `score_pct` (`null` when denominator is 0), and an explicit `formula_explanation`. Zero synthetic maturity scores are fabricated.

---

## 3. Module Map

| File | Responsibility |
|---|---|
| `crates/alpha-product/src/types.rs` | Product, discovery, provenance, roadmap, 10-gate, release, and health DTOs |
| `crates/alpha-product/src/discovery.rs` | Local repository & manifest inspection |
| `crates/alpha-product/src/intelligence.rs` | Product definition, architecture report, 9-track default roadmap |
| `crates/alpha-product/src/roadmap.rs` | Cycle & file-scope validation, gate enforcement, `alpha_plan::VersionedPlan` export |
| `crates/alpha-product/src/docs_gen.rs` | Grounded Markdown documentation draft generator |
| `crates/alpha-product/src/release.rs` | Release readiness checks & SHA-256 artifact checksums |
| `crates/alpha-product/src/health.rs` | Transparent metric calculation with formulas |
| `crates/alpha-product/src/store.rs` | Persistence & Scenarios A–D cross-subsystem integration |
| `desktop/src-tauri/src/product_commands.rs` | Tauri IPC bridge |
| `desktop/src/pages/ProductPage.tsx` | Product Engine workspace UI |
