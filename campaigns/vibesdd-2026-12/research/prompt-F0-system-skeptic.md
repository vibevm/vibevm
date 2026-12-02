##subagent-quiet-clause

ROLE: Stage F0 Design & System Skeptic + Cross-Spec Reconciler Audit (`READ-ONLY ON REPO`).

STRICT LOCKS:
1. READ-ONLY on code and PROP XML files: Do NOT edit Rust code, Cargo files, PROP files, or git state. Write ONLY `/data/git/vibevm/campaigns/vibesdd-2026-12/research/SYSTEM-SKEPTIC.md`.
2. Read EXCLUSIVELY from `/data/git/vibevm` (NOT your older worktree checkout!).
3. Do NOT spawn subagents, do NOT use the network, do NOT read `PROP-055`.
4. Every finding MUST cite concrete locators (`PROP-0NN#FACT`, `DESIGN.md §N`, or `crates/...::item`).

Goal: Catch EVERY cross-spec contradiction, duplicate/clashing command or wire protocol, missing shared interface between milestones, or global UX/architecture flaw across our newly authored `PROP-086..092` + amended `PROP-071/078/079/080/081/084` + `DESIGN.md` + `PLAN.md` BEFORE we launch 7 parallel Decomposers!

Read:
- `/data/git/vibevm/campaigns/vibesdd-2026-12/CONTRACT-01.md`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/DESIGN.md`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/PLAN.md`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/DECISIONS.md`
- ALL 7 new specs under `/data/git/vibevm/vibevm/vibespecs/common/`:
  `PROP-086`, `PROP-087`, `PROP-088`, `PROP-089`, `PROP-090`, `PROP-091`, `PROP-092`
- Key amended sections of `PROP-071`, `PROP-078`, `PROP-079`, `PROP-080`, `PROP-081`, `PROP-084` (check `git -C /data/git/vibevm diff vibevm/vibespecs/common/`).

Check specifically:
1. **Cross-PROP contradictions:** Do `PROP-086..092` disagree with each other or with `DESIGN.md` / amended `PROP-071..084` on any CLI command/flag, wire protocol name/version/fields, error code, file path, exit code, or MCP tool schema? (Especially check `PROP-086` vs `PROP-087` on `plan_fold` step 7; `PROP-086` vs `PROP-090` on `spec new`/`spec fmt` Markdown; `PROP-088` vs `PROP-091` on `process.toml` & `[bootstrap]`; `PROP-087` vs `PROP-089` on `specmap` & `S-4` coverage; `PROP-090` vs `PROP-078`/`081` on `Section.label` & slots.)
2. **Producer/consumer seams between milestones:** Where does milestone Y depend on a type/function/protocol created by milestone X? Are every shared crate boundary and capability dependency in `PLAN.md` explicit and deadlock-free?
3. **Hidden codebase traps before decomposition:** Spot-check key files in `/data/git/vibevm/crates/` (`vibe-cli/src/cli/command.rs`, `vibe-mcp/src/tools.rs`, `vibe-specdoc/src/doc.rs`, `vibe-core/src/manifest/package.rs`, `core-ai-native-specmap/schemas/specmap.jtd.json`) for any 600-line file budget, exhaustive match, or JTD codegen trap that decomposers MUST know in `DESIGN.md`.
4. **Global simplicity / coherence:** Is there any redundant command, confusing overlap, or missing invariant that is 10x cheaper to fix right now in `DESIGN.md`/PROPs than after 80+ entries are written?

Output format (`/data/git/vibevm/campaigns/vibesdd-2026-12/research/SYSTEM-SKEPTIC.md`):
- [ ] F0-NNN | sev:<high|med|low> | <kind: spec-clash|design-drift|seam-gap|code-trap|ux-bloat> | <locators> | <verified problem> | <exact minimal fix in PROP/DESIGN/PLAN>

Include a `## Verified Clean Seams` section naming at least 6 cross-PROP seams you checked and confirmed consistent.

Finish with `worker_done` (at most 15 lines): counts by severity & kind; top 5 findings that MUST be fixed before Stage E Decompose; any `DESIGN.md` updates needed.
Placement: this machine (local), the user named it.
