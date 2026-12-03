# CONTRACT — `VIBESDD-ADOPTION` Campaign

**Planned at baseline commit:** `04a7a88ee48c460d3547cbfea075ed0f06b4e653` (`/data/git/vibevm`, workspace `1.0.14`)  
**Source Mode 1 Audit:** `/home/olegchir/vibevm-sdd-plan/vibesdd-adoption/audit/` (`TRIAGE.md`, `DECISION-SHEET.md`, `01-vision-adoption-upgrade-antislop.md` v1.3)  
**Mandate ID:** `OWNER-VIBESDD-ADOPTION-20261203`  
**Mode:** Process Neon v1.4 Mode 2 (`Full Decomposition` — planning, not execution).

---

## 1. Verbatim Owner Goal & Frozen Product Decisions

### Original Prompts (2026-12-03)
- Convert and upgrade legacy and existing projects into modern VibeSDD using popular supported agents, spanning: (1) pure code, (2) code + docs/schemas, (3) partial/informal specs, (4) OpenSpec, (5) SpecKit (+ Kiro), (6) older VibeVM without VibeSDD (classic example: VibeVM itself), (7) newer VibeVM slightly outdated; plus a full multi-axis taxonomy.
- Use an agentic mode where the agent asks `vibevm` what to do next and `vibevm` returns an executable prompt (acting like an MCP/plugin driver without rewriting each agent).
- Add **Anti-Slop** for bloated VibeVM codebases grown under uncontrolled / weak-model development — reverse-engineering *meaning*, not just *form* — including **Dead Code Elimination (DCE)**, **Dead Spec Elimination (DSE)**, and **Dead Test Elimination (DTE)**.
- Incorporate optional **AI-Native Rust (`org.vibevm.ai-native/rust-ai-native`)** (and TypeScript/Go siblings) as a high-leverage refactoring/telemetry accelerator when installed.

### Frozen Product Freeze Answers (2026-12-03)
1. **Wave 1 Target:** `/data/git/vibevm` itself first (mixed-version bridge + 1 real host change slice, no blanket 47-package bump; full Track D in Wave 2) **[D-1 = A]**.
2. **Host `ZERO-BYPASS`:** All future edits to host project baseline units go through `vibe change` fold; untouched historical `PROP-*` XMLs stay as-is **[D-2 = A]**.
3. **Packaging:** Keep `org.vibevm.world/vibesdd@1.0.14` immutable on disk; cut **`org.vibevm.world/vibesdd@1.0.15`** (`min_vibe_version = "1.0.14"`, 6 skills adding `vibe-workflow-driver` + workflow recipes for fast, convenient single-package UX); ship **Process Neon v1.4** on-demand in **`org.vibevm.world/working-rules@1.0.14`** (fixing the stale `1.0.12` boot paths) **[D-3 = B]**.
4. **Portable Workflow State:** User's choice between `private` (untracked local) and `shared` (git-committed), using one publishable-by-construction portable format strictly separate from `steward/plan.toml`, with explicit preview before publish and honest `move --to private` (relocating future writes, never claiming to erase Git history) **[D-4 = A]**.
5. **Prompt Broker Transport:** **CLI-first** in Wave 1; once CLI is proven, port the same lower library engine onto **MCP** (`InlineBackend` tools + native MCP Prompts) in Wave 3.
6. **Approval Authenticity & Three-Level Control Switch:** Every `OWNER_GATE` decision is digest-bound (`candidate_sha256` + `base_revision` + `step_id`), PLUS a first-class 3-level control switch (`strict` | `yolo-arch-guard` [**DEFAULT**] | `yolo`) expressible in specs, config, CLI (`--control-level`), and designed for a future GUI dropdown **[D-5 = A + 3-level Control Switch]**:
   - `strict`: confirm every `OWNER_GATE`.
   - `yolo-arch-guard` (**DEFAULT**): auto-proceeds through routine/mechanical/non-architectural gates; stops at `OWNER_GATE` for architectural, contract-breaking, or irreversible decisions (`gate_class = "architectural"`).
   - `yolo`: zero user confirmations (equivalent to `--dangerously-bypass-permissions`), recording honest `approval_mode = "yolo"` provenance in the audit trail.
7. **Cold Skeptic:** Triggered by diff impact (norm retirement, merge, verifier loss, protected interface — never by "weak model" label); satisfied by fresh-context independent agent OR explicit human owner review; never same-session self-certification **[D-6 = A]**.
8. **Observational Telemetry + Auto-Control:** Core `vibe diagnose` and `vibe audit slop` remain strictly observational/advisory (`PROP-087`/`PROP-089`), PLUS ship a ready-to-run automation script and an explicit **auto-control mode setting** (`auto_control = "advisory" | "enforce-ratchet"`) for projects opting into automated CI/unattended ratchet enforcement **[D-7 = A + auto-control script & mode]**.
9. **Tombstones & Compatibility:** `Retext` for prose-only cleanup; `spec/void` tombstone + `heir` hint + explicit local `#[spec]`/`scope!` edge migration in the same reviewed change for merges/retirements; unknown external consumers reported honestly via `registry check-compat` **[D-8 = A]**.
10. **External SDD & Clients + Antigravity/Claude Profile:** Project skills via `vibe skill install` for supported loaders + CLI-bootstrap for `Cursor`/`Antigravity`/`Claude Desktop` in Wave 1; reuse existing `vibe-dialect` (OpenSpec 2.2 `changes/archive/` & SpecKit 1.4) for non-destructive preview + staged pinned fold in Wave 3; include an explicit optional orchestration profile for **Antigravity lead -> external Claude Code workers** to drive Track D Anti-Slop **[D-9 = A + Antigravity/Claude profile]**.
11. **Optional AI-Native Stack Accelerator:** Core `vibe-workflow` has zero hard dependency on `org.vibevm.ai-native/*`; when `rust-ai-native` (or `typescript-ai-native` / `go-ai-native`) is detected in the project's manifest/lock, automatically expose and integrate `health` (`latest.json`, `danger_band_files`, `deviation_debt`), `conform check`, `tripwire`, `fast-loop`, `codemod`, `tcg`, and `BROWNFIELD-PROTOCOL-v0.1` (`tests-baseline.json`, `discipline/golden/`, `intent.json`, `debt.json`) in Track D and Track R **[D-10 = A]**.
12. **Track D Optimization Trinity:** Explicitly include **DCE** (Dead Code Elimination), **DSE** (Dead Spec Elimination), and **DTE** (Dead Test Elimination) behind behavioral witnesses, Cold Skeptic, and `OWNER_GATE`.

---

## 2. Observable Done Criteria (Campaign Closeout)
1. Normative specifications `PROP-093`, `PROP-094`, `PROP-095`, `PROP-096` live under `vibevm/vibespecs/common/`, parse cleanly, and all their facts reach `status="impl/done"` upon campaign execution.
2. `crates/vibe-workflow` builds and passes unit/integration tests with zero Cargo crate cycles, **zero new `conform` violations** (preserving baseline 146 ambient / 0 new across all gated crates), and `specmap --check` clean (0 suspects, 0 gated orphans, 0 unresolved host edges).
3. `/data/git/vibevm` itself adopts `vibesdd@1.0.15` + `working-rules@1.0.14` (mixed-version Wave 1 bridge) and passes a real end-to-end host change slice + `private <-> shared` workflow relocation + `control_level` (`strict` / `yolo-arch-guard` / `yolo`) tests.
4. `Track D` (`DCE` + `DSE` + `DTE`, observational telemetry, auto-control script & mode, `rust-ai-native` Stack Accelerator, Antigravity/Claude Code orchestration profile), compositional `Track U`, and `DESLOP-*` offline evals pass on fresh binaries.
5. `vibe-mcp` exposes `workflow_*` tools and native MCP `prompts/list` & `prompts/get` over the shared `vibe-workflow` core; `Track F` (reusing `vibe-dialect` OpenSpec 2.2 / SpecKit 1.4 + Kiro EARS + schema extractors), `Track R` (Characterization + Reflexion + Strangler Fig + `BROWNFIELD-PROTOCOL` bridge), and `MIG-*` offline evals pass on fresh binaries.

## 3. Explicitly Out of Scope
- Modifying or invalidating `org.vibevm.world/vibesdd@1.0.14`, `PROP-091` (1.0.14 contract), or `PROP-092`'s fixed 12-case `EVAL-01..12` corpus.
- Bumping all 47 `v1.0.13` packages to `1.0.14` in Wave 1.
- Building GUI desktop/web widgets now (we specify the clean closed `ControlLevel` & `AutoControlMode` wire/config enums so the future GUI dropdown binds directly with zero redesign).
- Running `git push` or publishing to remote registries without explicit owner authorization.
- Using native built-in subagents (`invoke_subagent`, `define_subagent`, `swarm`, `run_workflow` are strictly forbidden; use only external Orca peers on `cc2` `claude/fable` `--keep-open`).
