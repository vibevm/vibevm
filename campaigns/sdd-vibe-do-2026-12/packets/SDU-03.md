##subagent-quiet-clause
Do NOT read the repository's 145k boot lane (`STATIC.xml`, `INDEX.md`, `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`). Read ONLY the files explicitly named in this packet.

### Standing Rules to Read First
1. `vibevm/vibepacks/org.vibevm.sdd/bounded/v1.0.16/rules/worker.md`
2. `vibevm/vibepacks/org.vibevm.world/git-practices/v1.0.16/vibevm/vibespecs/boot/05-flow-git-practices.xml` (zero AI attribution in commits/comments — never include `Co-authored-by`; Conventional Commits; never run `git push`).

### Step 0 — Pin Your Worktree to Baseline `23cc5e649d8cb984c26f38eeecdb392bac09e54b`
```bash
git fetch /data/git/vibevm 23cc5e649d8cb984c26f38eeecdb392bac09e54b
git checkout -B sdu/SDU-03 23cc5e649d8cb984c26f38eeecdb392bac09e54b
git status --short
```

### Task `SDU-03` — `org.vibevm.sdd/vibesdd@1.0.16`: Short `vibe-*` Flag-Free Skill Suite & Verbatim Reference Workday

#### Allowed Read Paths
- `/data/git/vibevm/campaigns/sdd-vibe-do-2026-12/CONTRACT.md` (§2.2)
- `/data/git/vibevm/campaigns/sdd-vibe-do-2026-12/REFERENCE-WORKDAY.md` (must be copied byte-for-byte!)
- `vibevm/vibepacks/org.vibevm.sdd/vibesdd/v1.0.16/**`
- `crates/vibe-cli/tests/trinity_w1_vibesdd.rs` (lines 1860–2260 for T1–T5 hygiene, line limits, and closure rules)
- `crates/vibe-agent-projection/src/pkgskill/projection/closure.rs` (lines 40–165 for `scan_unresolved` backtick/link scanner rules!)

#### Strictly Scoped Write Perimeter (DO NOT touch any file outside `vibevm/vibepacks/org.vibevm.sdd/vibesdd/v1.0.16/`! Never create `boot/INDEX.md` inside `vibepacks`!)
- `vibevm/vibepacks/org.vibevm.sdd/vibesdd/v1.0.16/**`

#### Exact Requirements
1. **Byte-Identical Verbatim Reference Workday (`GF-11`):**
   - Copy `/data/git/vibevm/campaigns/sdd-vibe-do-2026-12/REFERENCE-WORKDAY.md` byte-for-byte to `vibevm/vibepacks/org.vibevm.sdd/vibesdd/v1.0.16/references/reference-workday.md` (at package root `references/`, outside `vibevm/vibespecs/`). Verify its SHA-256 equals `2ef1919940aa50097e89026bf966eb547aa5d8ed840c45c7699c514208dc4729`.
2. **Rename & Expand `vibesdd/v1.0.16/vibe.toml` `[[skill]]` Roster (11 skills total):**
   - Keep `[requires.packages]` with ONLY `"flow:org.vibevm.world/git-practices" = "=1.0.16"` and `[recommends]` with `packages = ["org.vibevm.sdd/quickplan@1.0.16"]`.
   - Delete retired `skills/vibesdd-{change,build,review-fold,inspect,adopt}/` directories after migrating them.
   - CRITICAL `diagnose.rs` & `closure.rs` Rules (`GF-05`, `GF-09`):
     - **Every single file** inside `skills/<name>/**` MUST be matched by that skill's `include = [...]` array in `vibe.toml` (`diagnose.rs` checks every slot file under `skills/<name>/`!).
     - Across the 9 non-transition flagship skills (`vibe`, `vibe-change`, `vibe-build`, `vibe-fold`, `vibe-inspect`, `vibe-adopt`, `vibe-do`, `vibe-do-group`, `vibe-workflow-driver`), `vibe --json skill install` MUST report **`0` `unresolved_references`**! Never reference a file outside `skills/<name>/` using bare unfenced `` `dir/file.ext` `` or `](dir/file.ext)` — put cross-package / package-root paths inside fenced code blocks (` ``` `) or use `<locked-version>` / `flow:org.vibevm.sdd/bounded#rules/do-group.md` syntax!
   - The 11 skills:
     1. **`vibe`** (`skills/vibe`, `include = ["SKILL.md", "references/**"]`, `SKILL.md <= 26` lines):
        - Read-only project compass + natural-language router + 1-screen lifecycle & 3-gear map (`references/guide.md`).
        - With no args or status question: inspect active `quickplan` campaign branch (if bound) and `vibe change list` / `vibe process status --change ID --with-gates`; report open changes by human title/slug and suggest the **one** next command (`/vibe-change`, `/vibe-build`, `/vibe-fold`, `/vibe-do`, `/vibe-do-group`, or `steward-campaign`).
        - Route campaign requests ("open/switch/add/close campaign") to `steward-campaign` (when `org.vibevm.sdd/quickplan` is installed) and engine workflow tracks (`bridge`, `upgrade`, `deslop`, `import`, `adopt`) to `vibe-workflow-driver`.
     2. **`vibe-change`** (from `vibesdd-change`, `include = ["SKILL.md", "references/**"]`, `SKILL.md <= 26` lines):
        - Preserve all T1 invariants (`Explore`, `Start`, `Update`, Intent-Firewall, counter-argument + `kill` option on undecided proposals, prior ADR check, closed-vocabulary consistency, single-source anchor citations).
        - Agent-First UX: user never types `chg-*` or CLI flags. Explicitly **forbid `vibe spec new` and direct `vibespecs/` edits during open-change authoring** (`SK-03`): teach the exact 2-step new-document delta recipe in `references/start.md` (`vibe change op add-doc --change ID --target spec://GROUP/NAME/domain/doc --title "Title" --pin` followed by `vibe change op add --change ID --parent spec://GROUP/NAME/domain/doc --target spec://GROUP/NAME/domain/doc#UNIT ... --pin` — note `--parent` has NO `#root`!). When an active branch-bound `quickplan` node exists, record the outward change ID in that plan node.
     3. **`vibe-build`** (from `vibesdd-build`, `include = ["SKILL.md", "references/**"]`, `SKILL.md <= 26` lines):
        - Preserve all T2 invariants (`Resume`, `Choose a ready slice`, `Observe the behavior`, `Diagnose an unexpected result`, `Discover capabilities without running them`, redacted untrusted logs, immutable diagnosis, SDD escalation to `vibe-change`, honest reproduction).
        - Auto-select the single open change when ID is omitted (if `>= 2` open, list human titles/slugs and ask). Under the hood, run `vibe coverage --change ID` and **capability-gated** `vibe specmap --check --with-change ID` (when `specmap.toml` is present; skip `specmark` macros in languages/projects without a configured specmark/specmap stack, `M1-D3`). Never run "early fold/apply" before coding.
     4. **`vibe-fold`** (from `vibesdd-review-fold`, `include = ["SKILL.md", "references/**", "scripts/hygiene_check.py"]`, `SKILL.md <= 26` lines):
        - Preserve `scripts/hygiene_check.py` (0 verdict tokens!), conditional ripple check, intent-drift stop back to `vibe-change`, whole-delta stale-pin reconciliation, and lost-response recovery in `references/reconcile.md`.
        - Enforce **2-phase human UX**: Phase 1 auto-selects the single open change (or asks by title/slug) and runs read-only `vibe change review ID --against REF --with-coverage` + `vibe change fold ID --plan-only`, presenting a concise human summary and asking for confirmation; Phase 2 (only after explicit human approval) runs `vibe change fold ID`, refreshes `vibe specmap` if `specmap.toml` exists, runs `vibe change close ID`, commits if authorized, and updates any bound `quickplan` leaf (`evidence = ["<commit-sha>"]`, `state = "accepted"`, refreshing `steward-goal` & `steward-tree`).
     5. **`vibe-inspect`** (from `vibesdd-inspect`, `include = ["SKILL.md", "references/**"]`, **`SKILL.md <= 10` lines**!):
        - Update `name: vibe-inspect`. **STRICT T4 GUARD:** ZERO occurrences of `"PASS"`, `"BLOCK"`, `"ready to merge"` in `SKILL.md` or `references/report.md`, and keep the exact 5 `## ` headings and 11 fenced CLI commands in `references/report.md`!
     6. **`vibe-adopt`** (from `vibesdd-adopt`, `include = ["SKILL.md", "references/**", "scripts/drift_check.py"]`, `SKILL.md <= 26` lines):
        - Update `name: vibe-adopt`. **STRICT T5 GUARD:** keep strictly 2 phases (`Observe` with `drift_check.py`, `Promote`) and all existing T5 phrases intact!
     7. **`vibe-do`** (`skills/vibe-do`, `include = ["SKILL.md", "references/**"]`, `SKILL.md <= 26` lines + `references/do-modes.md`):
        - Lock-verified single-repo Process Neon autopilot: resolve `flow:org.vibevm.sdd/bounded` in consumer `vibe.lock`, verify installed manifest (`org.vibevm.sdd/bounded@1.0.16`) and role cards (`decomposing.md`, `neon-audit.md`, `neon-decompose.md`, `lead-bounded.md`, `worker.md`); if absent/incompatible, refuse delegation and offer step-by-step `vibe-change` -> `vibe-build` -> `vibe-fold`.
        - Disambiguation & 2 Entry Points (`SK-04`):
          - **Entry Point A (`0` open changes + task description, or explicit new-change choice):** Mode 1 parallel read-only audit & cold skeptic -> **Owner Gate 1** (`CONTRACT.md` freeze) -> Mode 2 (`vibe change new` + `add-doc`/`op --pin` + decomposition + mandatory fresh cold **Gate F** review) -> Mode 3 bounded workers (each receiving ONLY its revision-pinned packet + `worker.md`, zero private `.vibe/steward` discovery, verifying tests + `vibe specmap --check --with-change ID`) -> **Owner Gate 2** (`vibe-fold` preview -> `fold` + `close`).
          - **Entry Point B (invoked with no args when `1` open pinned change exists, or with an existing change ID/slug):** skip Mode 1 product interrogation -> verify pins (`vibe change check ID`) + Gate F cold entry review -> Mode 3 bounded workers -> **Owner Gate 2** (`vibe-fold`).
          - If `1` open change exists AND free-text task args are given: ask whether to continue/amend the open change or start a second change. If `>= 2` open changes exist without an explicit target: list titles/slugs and stop.
        - Adaptive Gear-Shift: allow fast-lane downshift to direct `vibe-change -> vibe-build -> vibe-fold` ONLY when `<= 2` files, `0` public-API/wire/schema changes, and `0` open product forks; never bypass `--pin` or `vibe-fold` confirmation. When pre-check detects cross-repository contract changes, recommend switching to `vibe-do-group`.
     8. **`vibe-do-group`** (`skills/vibe-do-group`, `include = ["SKILL.md", "references/**"]`, `SKILL.md <= 26` lines + `references/group-binding.md`):
        - Lock-verified multi-party (`N >= 2`, native `N >= 3`) group autopilot resolving `flow:org.vibevm.sdd/bounded@1.0.16` -> `rules/do-group.md`, `rules/do-group.templates.md`, and pluggable routing driver `routing=<driver-id>` (`rules/routing/DRIVER-CONTRACT.md` -> `<group>/<pkg>#<path>` or `rules/routing/<id>.md`, or owner-confirmed environment proposal when `routing=` is omitted).
        - Supports Entry Point A (new cross-repo wave) and Entry Point B (1-turn resume from `GROUP-STATE.toml`), binding local native changes via `vibe change new` + `add-doc`/`op --pin` at Mode 2 and 2-step `vibe change fold` + `vibe change close` at Unified Owner Closure Gate. Zero private stewardship paths in `GROUP-STATE.toml`.
     9. **`vibe-workflow-driver`** (keep skill name `vibe-workflow-driver` and all 7 `references/*.md` files intact; update `SKILL.md` table destinations from `vibesdd-*` to `vibe-inspect`, `vibe-adopt`, `vibe-change`, `vibe-build`, `vibe-fold`, plus `vibe` / `vibe-do` / `vibe-do-group` rows, and update `vibe change apply` -> `vibe change fold` in `Onboard`).
     10. **`openspec-to-vibesdd`** (update `vibesdd-adopt` -> `vibe-adopt` in `SKILL.md:22`) & **11. `speckit-to-vibesdd`** (keep intact).
3. **Update Package Boot, Protocol, README & Bootstrap Docs:**
   - `vibevm/vibespecs/boot/00-flow-vibesdd.xml` (`<= 500` tokens!): update skill list to `vibe vibe-change vibe-build vibe-fold vibe-do vibe-do-group vibe-inspect vibe-adopt vibe-workflow-driver` and state the single-fold-at-end rule (never edit `spec://` directly; fold once after verification).
   - `vibevm/vibespecs/flows/vibesdd/PROTOCOL.xml`: keep ALL existing XML fact anchor tags (`<BASELINE>`, `<CHANGE>`, `<PINS>`, `<REVIEW>`, `<COVERAGE>`, `<ZERO-BYPASS>`, `<ORDER>`, `<RESUME>`, `<PROMOTE>`) intact (`SK-17`), updating `<ORDER>` prose to `Start with vibe-change, implement with vibe-build, then use vibe-fold (or run vibe-do for bounded single-repo delivery and vibe-do-group across repositories). Use vibe for status routing, vibe-inspect at any time and vibe-adopt once per brownfield project.` (single-line XML elements, zero multi-line `<td>`).
   - Update `README.md` (preserving `vibe workflow diagnose` + `[vibe-inspect recipe](skills/vibe-inspect/references/report.md)` before track launch!) and `bootstrap/workflow-driver.md`.
   - Clean-room rule: zero `vcode`, `codkit`, `lingam`, `astra`, `fable`, `opus`, `--lang ru`, `/home/`, `/tmp/`, `/ops\b`, `m1`..`m10`, or remaining `vibesdd-(change|build|review-fold|inspect|adopt)`.

#### Mandatory Verification Before Committing
1. Verify `sha256sum vibevm/vibepacks/org.vibevm.sdd/vibesdd/v1.0.16/references/reference-workday.md` is `2ef1919940aa50097e89026bf966eb547aa5d8ed840c45c7699c514208dc4729`.
2. Verify `/data/git/vibevm/target/debug/vibe --json check --path vibevm/vibepacks/org.vibevm.sdd/vibesdd/v1.0.16` has zero findings other than `boot_index_missing_entry`.
3. Verify line caps (`wc -l`): `vibe-inspect/SKILL.md <= 10`; `vibe`, `vibe-change`, `vibe-build`, `vibe-fold`, `vibe-adopt`, `vibe-do`, `vibe-do-group` `SKILL.md <= 26`; `00-flow-vibesdd.xml <= 500` whitespace tokens; zero `vibesdd-(change|build|review-fold|inspect|adopt)` strings; zero verdict tokens in `vibe-inspect` / `hygiene_check.py` / `drift_check.py`; zero clean-room banned tokens.
4. Scratch consumer test under `$TMPDIR`: install `"flow:org.vibevm.sdd/vibesdd" = "=1.0.16"` + `"flow:org.vibevm.sdd/bounded" = "=1.0.16"` offline (`--offline --no-default-registry --registry "$PWD/vibevm/vibepacks"`), run `vibe check --path "$SCRATCH"` (0 errors, 0 warnings), run `vibe --json skill install --path "$SCRATCH" --agent codex`, verify all 11 skills project and the 9 non-transition flagship skills have **0** `unresolved_references`, and run projected `vibe-fold/scripts/hygiene_check.py --help` & `vibe-adopt/scripts/drift_check.py --help` under `python3`; clean up `$SCRATCH`.

Commit cleanly on `sdu/SDU-03` (no AI attribution, no push) and report commit SHA and file line counts.
Placement: this machine (local), the user named it.
