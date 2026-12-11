##subagent-quiet-clause
Do NOT read the repository's 145k boot lane (`STATIC.xml`, `INDEX.md`, `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`). Read ONLY the files explicitly named in this packet.

### Standing Rules to Read First
1. `vibevm/vibepacks/org.vibevm.sdd/bounded/v1.0.16/rules/worker.md`
2. `vibevm/vibepacks/org.vibevm.world/git-attribution-policy/v1.0.16/vibevm/vibespecs/boot/55-flow-attribution-policy.xml`
3. `vibevm/vibepacks/org.vibevm.world/git-conventional-commits/v1.0.16/vibevm/vibespecs/boot/31-flow-conventional-commits.xml`
(Zero AI attribution in commits/comments — never include `Co-authored-by`; Conventional Commits; `< 600` physical lines on every touched `.rs` file; never run `git push`; workers have **no authority to fold or close** native changes.)

### Step 0 — Verify Integrated Wave 1 Branch `sdu/SDU-05`
Verify `git rev-parse --abbrev-ref HEAD` is `sdu/SDU-05` and `git status --short` is clean before making edits.

### Task `SDU-05` — Host `1.0.16` Materialization Refresh, Pinned Native Change `sdd-vibe-do-2026-12` (Pre-Fold Dogfooding), & `1.0.16` Trinity Verification Suite

#### Allowed Read Paths
- `/data/git/vibevm/campaigns/sdd-vibe-do-2026-12/CONTRACT.md`
- `/data/git/vibevm/campaigns/sdd-vibe-do-2026-12/REFERENCE-WORKDAY.md`
- `vibe.toml`, `vibe.lock`, `specmap.toml`
- `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`
- `vibevm/vibespecs/common/PROP-094-host-adoption-neon-and-accelerators.xml`
- `vibevm/vibespecs/design/README.md`
- `vibevm/vibepacks/org.vibevm.sdd/{bounded,vibesdd,vibeopenspec,vibespeckit,quickplan}/v1.0.16/**`
- `crates/vibe-cli/src/commands/specmap/check.rs`
- `crates/vibe-cli/src/commands/init/sdd_onboarding.rs`
- `crates/vibe-cli/tests/{trinity_w0b_packs.rs, trinity_w0b_packs/bounded.rs, trinity_w0b_packs/sdd.rs, trinity_w1_vibesdd.rs, trinity_w2_openspec.rs, trinity_w3_speckit.rs, wave1_flow.rs, wave1_host_enrollment.rs, vibesdd_package_surface.rs, cli_fold_and_specmap_overlay.rs, cli_init_sdd_onboarding.rs}`
- `crates/vibe-cli/tests/common/**`

#### Strictly Scoped Write Perimeter
- `vibe.lock` and regenerated host materializations (`vibevm/vibedeps/**`, `vibevm/vibespecs/boot/{INDEX.md, STATIC.xml}`, `AGENTS.md`, `CLAUDE.md`, `GEMINI.md` — ONLY via `vibe update` / `vibe install`, never hand-edited except normalizing worktree `source_url` paths in `vibe.lock` to `file:///data/git/vibevm/vibevm/vibepacks`!)
- `vibevm/vibespecs/changes/sdd-vibe-do-2026-12/**` (via `vibe change new` and `vibe change op ... --pin` — **leave open and pinned; do NOT run `vibe change fold` or `vibe change close`!**)
- `crates/vibe-cli/src/commands/specmap/check.rs` (adding `#[specmark::spec(implements = ...)]` citation only, keeping `< 600` lines)
- `crates/vibe-cli/src/commands/init/sdd_onboarding.rs` (adding `#[specmark::spec(implements = ...)]` citation only, keeping `< 600` lines)
- `crates/vibe-cli/tests/trinity_1016_do_and_ux.rs` (new integration test file, `< 600` physical lines!)

**HARD PROHIBITIONS:**
- **NEVER touch `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml` or `PROP-092-vibesdd-lessons-evals-and-trials.xml` or any `v1.0.14` / `v1.0.15` package slot!** (`wave1_flow.rs` enforces byte-identity on `PROP-091` and `PROP-092`.)
- **NEVER directly edit `vibevm/vibespecs/common/PROP-080*`, `PROP-094*`, or `vibevm/vibespecs/design/*`** — baseline specs are mutated ONLY later by coordinator `vibe change fold` (`ZERO-BYPASS`).

#### Exact Requirements

1. **Build `vibe` & Refresh Host `1.0.16` Materializations:**
   - Run `cargo build --locked -p vibe-cli --bin vibe`.
   - Run `./target/debug/vibe update --offline --no-default-registry --reselect-source --assume-yes --registry "$PWD/vibevm/vibepacks"` and `./target/debug/vibe install --offline --no-default-registry --assume-yes --registry "$PWD/vibevm/vibepacks"` so host `vibe.lock`, `vibevm/vibedeps/org.vibevm.sdd.*/1.0.16/`, and `vibevm/vibespecs/boot/` match the updated `1.0.16` packages.
   - Normalize `vibe.lock` so every local `file:///.../vibevm/vibepacks` `source_url` uses `file:///data/git/vibevm/vibevm/vibepacks` (zero `vibevm-builder-*` worktree paths in `vibe.lock`!).
   - Verify `AGENTS.md`, `CLAUDE.md`, and `GEMINI.md` remain byte-identical (`cmp AGENTS.md CLAUDE.md && cmp AGENTS.md GEMINI.md`), and verify host `./target/debug/vibe install` did NOT create `.claude/skills/vibe*` or `.agents/skills/vibe*` in the host root (`project.process_mode` is `None` on host).

2. **Author & Pin Native Change `sdd-vibe-do-2026-12` (Open & Unfolded):**
   - Run `./target/debug/vibe change new --id sdd-vibe-do-2026-12 --title "Short vibe-* skills, vibe-do / vibe-do-group, and reference workday"`.
   - Populate `vibevm/vibespecs/changes/sdd-vibe-do-2026-12/intent.md` and `acceptance.md` with concise, concrete intent and acceptance criteria *before* staging operations.
   - Stage & pin **4 operations** (`--pin` on every `vibe change op`):
     a. **`add-doc`** creating `spec://org.vibevm.core/vibevm/design/sdd-reference-workday` (`--title "Эталонная история рабочего дня разработчика (VibeSDD + Quickplan)" --pin`).
     b. **`add`** under `--parent spec://org.vibevm.core/vibevm/design/sdd-reference-workday` targeting `spec://org.vibevm.core/vibevm/design/sdd-reference-workday#reference-workday` (`--kind guide --title "1. Эталонная история (payflow: две кампании и три передачи)" --pin`) whose XML payload contains:
        - `<p><REFERENCE-WORKDAY-STORY fact="true" status="spec/done" requires="documentation">Canonical developer workday narrative covering interleaved multi-campaign stewardship and the three SDD execution gears (`vibe-change`/`vibe-build`/`vibe-fold`, `vibe-do`, and `vibe-do-group`), preserved verbatim in the fenced Markdown block below and mirrored byte-for-byte in `org.vibevm.sdd/vibesdd@1.0.16` `references/reference-workday.md`.</REFERENCE-WORKDAY-STORY></p>`
        - `<fence lang="markdown">...100% EXACT VERBATIM BYTES of /data/git/vibevm/campaigns/sdd-vibe-do-2026-12/REFERENCE-WORKDAY.md (XML-escaping `&`, `<`, `>` if any exist so unescaping yields the exact SHA-256 `2ef1919940aa50097e89026bf966eb547aa5d8ed840c45c7699c514208dc4729`!)...</fence>`
        - Verify via `./target/debug/vibe change fold sdd-vibe-do-2026-12 --plan-only --json` (and/or folding in a temporary scratch copy, NEVER in the real checkout) that `SpecDoc` round-trips the `<fence lang="markdown">` content cleanly with 0 `fold-would-reformat` diagnostics and preserves the exact `REFERENCE-WORKDAY.md` text!
     c. **`add`** under `--parent spec://org.vibevm.core/vibevm/common/PROP-080` targeting `spec://org.vibevm.core/vibevm/common/PROP-080#fold-command-and-specmap-overlay` (`--title "11. Primary fold verb and change-overlay specmap check" --pin`) carrying `<p><FOLD-COMMAND-AND-SPECMAP-OVERLAY fact="true" status="impl/done" requires="implementation,verification">...</FOLD-COMMAND-AND-SPECMAP-OVERLAY></p>` specifying `vibe change fold` (with `visible_alias = "apply"` preserving `vibe-fold-plan/1` and `vibe-fold-result/1`) and `vibe specmap [--check] [--with-change <ID>]` across `[project]` and `[package]` roots for native VibeSDD, OpenSpec 2.2, and SpecKit 1.4 (skipping with exit 0 when `specmap.toml` is absent and skipping saved-index byte comparison while `--with-change` is active).
     d. **`add`** under `--parent spec://org.vibevm.core/vibevm/common/PROP-094` targeting `spec://org.vibevm.core/vibevm/common/PROP-094#sdd-1016-do-and-short-skills` (`--title "6. The 1.0.16 short skills, do / do-group, and branch-bound campaigns" --pin`) carrying `<p><SDD-1016-DO-AND-SHORT-SKILLS fact="true" status="impl/done" requires="implementation,verification">...</SDD-1016-DO-AND-SHORT-SKILLS></p>` specifying the `1.0.16` `org.vibevm.sdd` surface (`vibe`, `vibe-{change,build,fold,inspect,adopt,do,do-group}`, `vos-do*`, `vsk-do*`, `bounded` `do-group.md` + pluggable `group-routing-driver/1`, `quickplan` package-root `skills/steward-campaign/SKILL.md` with `vibe wt switch --create`, zero-config `vibe init` + `vibe install` SDD onboarding gated on `process_mode`, and dynamic `!m.skills.is_empty()` `L7` diagnosis).
   - Add `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND-AND-SPECMAP-OVERLAY")]` in `crates/vibe-cli/src/commands/specmap/check.rs` and `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-094#SDD-1016-DO-AND-SHORT-SKILLS")]` in `crates/vibe-cli/src/commands/init/sdd_onboarding.rs`.

3. **Dogfood Pre-Fold Gates on the Live Host:**
   - `./target/debug/vibe change check sdd-vibe-do-2026-12` -> exits 0 (`fresh`).
   - `./target/debug/vibe process status --change sdd-vibe-do-2026-12 --with-gates` -> all 3 gates satisfied.
   - `./target/debug/vibe change fold sdd-vibe-do-2026-12 --plan-only` -> exits 0, all 4 operations `apply`, 0 refusals.
   - `./target/debug/vibe specmap --check --with-change sdd-vibe-do-2026-12` -> exits 0 (proving the host's new `implements` + `verifies` citations resolve against the open, unfolded change while `specmap.json` on disk is untouched!).
   - `cargo xtask specmap --check --with-change sdd-vibe-do-2026-12` -> exits 0!

4. **Author & Pass `crates/vibe-cli/tests/trinity_1016_do_and_ux.rs` (`< 600` lines):**
   - Annotate tests with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND-AND-SPECMAP-OVERLAY")]` and `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-094#SDD-1016-DO-AND-SHORT-SKILLS")]`.
   - Test 1 (`sdd_1016_five_packages_coexist_project_cleanly_and_pass_publish_compat`):
     - Install all 5 `org.vibevm.sdd/{bounded,quickplan,vibesdd,vibeopenspec,vibespeckit}@=1.0.16` packages offline into an XML consumer; assert `vibe check` passes with 0 errors/warnings; assert `STATIC.xml` / `INDEX.md` contain 0 references to `do-group` or `rules/routing`; assert `quickplan` `skills/steward-campaign/SKILL.md` remains raw `.md` with YAML frontmatter; project `--agent codex` and `--agent claude` and assert 0 collisions and 0 `unresolved_references` on all `vibe-*` flagship skills, `vos-do*`, `vsk-do*`, and `steward-campaign`; assert byte-identity of `vibesdd/v1.0.16/references/reference-workday.md` (`sha256:2ef1919940aa50097e89026bf966eb547aa5d8ed840c45c7699c514208dc4729`); and run `bounded@1.0.16` `portable` + single-owner obligation checks (covering `do-group*` and `rules/routing/*`).
   - Test 2 (`sdd_1016_zero_config_init_install_specmap_overlay_fold_and_l7_e2e`):
     - Full subprocess witness: `vibe init demo --vibesdd --registry <vibepacks>` -> `vibe install --offline --no-default-registry --assume-yes --registry <vibepacks>` -> verify `principles.xml`, `.agents/skills/vibe{,-change,-build,-fold,-do,-do-group}`, `.claude/skills/vibe*` auto-created -> author `specmap.toml` + small Rust lib citing a new spec fact -> `vibe change new` -> `vibe change op add-doc --pin` + `vibe change op add --pin` -> `vibe specmap --check --with-change <id>` passes BEFORE fold while plain `vibe specmap --check` fails -> `vibe change fold <id>` -> `vibe specmap` + `vibe specmap --check` pass -> `vibe change close <id>` -> `git init` + commit clean tree -> `vibe workflow diagnose --json` reports **`L7`**!

5. **Mandatory Verification Gates Before Commit:**
   - `TMPDIR=/tmp cargo test --locked -p vibe-cli --test trinity_1016_do_and_ux --test cli_fold_and_specmap_overlay --test cli_init_sdd_onboarding`
   - `TMPDIR=/tmp cargo test --locked -p vibe-cli --test trinity_w0b_packs --test trinity_w1_vibesdd --test trinity_w2_openspec --test trinity_w3_speckit --test wave1_flow --test wave1_host_enrollment --test vibesdd_package_surface`
   - `TMPDIR=/tmp cargo test --locked -p vibe-workflow --test diagnose_distinguishes_consumer_domains`
   - `./target/debug/vibe check` (on host), `./target/debug/vibe specmap --check --with-change sdd-vibe-do-2026-12`, `cargo xtask specmap --check --with-change sdd-vibe-do-2026-12`
   - Scoped `rustfmt --edition 2024 --check` on all touched `.rs` files, `wc -l < 600` on every touched `.rs` file, `cargo xtask fs-guard check` (0 stale, 0 violations), `cargo xtask conform check` (0 new findings).

Commit cleanly on `sdu/SDU-05` (leaving `sdd-vibe-do-2026-12` open & pinned, no AI attribution, no push) and report commit SHA, file line counts, and all gate outputs.
Placement: this machine (local), the user named it.
