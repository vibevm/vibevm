##subagent-quiet-clause
Do NOT read the repository's 145k boot lane (`STATIC.xml`, `INDEX.md`, `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`). Read ONLY the files explicitly named in this packet.

### Standing Rules to Read First
1. `vibevm/vibepacks/org.vibevm.sdd/bounded/v1.0.16/rules/worker.md`
2. `vibevm/vibepacks/org.vibevm.world/git-practices/v1.0.16/vibevm/vibespecs/boot/05-flow-git-practices.xml` (zero AI attribution in commits/comments — never include `Co-authored-by`; Conventional Commits; `< 600` physical lines on every touched `.rs` file; never run `git push`).

### Step 0 — Pin Your Worktree to Baseline `23cc5e649d8cb984c26f38eeecdb392bac09e54b`
Run immediately before reading or editing:
```bash
git fetch /data/git/vibevm 23cc5e649d8cb984c26f38eeecdb392bac09e54b
git checkout -B sdu/SDU-01b 23cc5e649d8cb984c26f38eeecdb392bac09e54b
git status --short
```

### Task `SDU-01b` — Zero-Config `vibe init` + `vibe install` SDD Onboarding & Dynamic `vibe-workflow` `diagnose.rs`

#### Allowed Read Paths
- `/data/git/vibevm/campaigns/sdd-vibe-do-2026-12/CONTRACT.md` (§1.3 and §1.4)
- `crates/vibe-cli/src/cli/init.rs`
- `crates/vibe-cli/src/commands/init/{mod.rs, process_plan.rs, root_role.rs, dialect.rs, stealth.rs, from_flow.rs}`
- `crates/vibe-cli/src/commands/install/{mod.rs, direct.rs, project_mcp.rs}`
- `crates/vibe-cli/src/commands/skill/mod.rs`
- `crates/vibe-agent-projection/src/{agents.rs, pkgskill/projection.rs}`
- `crates/vibe-workspace/src/bootstrap.rs` (or grep `vibe_workspace::bootstrap::apply` in `from_flow.rs`)
- `crates/vibe-workflow/src/diagnose.rs`
- `vibevm/vibespecs/common/{PROP-086-native-sdd-foundation.xml, PROP-094-host-adoption-neon-and-accelerators.xml}` (for existing baseline `#[specmark::spec]` citations ONLY!)

#### Strictly Scoped Write Perimeter (DO NOT touch any file outside this list!)
- `crates/vibe-cli/src/cli/init.rs`
- `crates/vibe-cli/src/commands/init/mod.rs` (**574 lines** at baseline — add at most <= 10 lines; put all logic in `sdd_onboarding.rs`!)
- `crates/vibe-cli/src/commands/init/process_plan.rs`
- `crates/vibe-cli/src/commands/init/from_flow.rs`
- `crates/vibe-cli/src/commands/init/sdd_onboarding.rs` (new child module)
- `crates/vibe-cli/src/commands/install/mod.rs`
- `crates/vibe-cli/src/commands/install/direct.rs` (**581 lines** at baseline — add at most <= 10 lines; put all logic in `sdd_projection.rs`!)
- `crates/vibe-cli/src/commands/install/sdd_projection.rs` (new child module)
- `crates/vibe-cli/tests/cli_init_sdd_onboarding.rs` (new integration test file)
- `crates/vibe-workflow/src/diagnose.rs` (**592 lines** at baseline — shrinks by ~7 lines!)

#### Exact Requirements
1. **`vibe init` registry-gated SDD flow dependency seeding (`cli/init.rs`, `init/process_plan.rs`, `init/sdd_onboarding.rs`):**
   - In `crates/vibe-cli/src/cli/init.rs`:
     - Remove `requires = "from_flow"` from `--registry` on `InitArgs` so `vibe init --registry <dir>` works without `--from-flow`!
     - Add `#[arg(long)] pub no_sdd_flow: bool` ("Do not add default org.vibevm.sdd flow dependencies for the selected process mode").
   - In `process_plan::create` (`crates/vibe-cli/src/commands/init/process_plan.rs`), capture `let existed = root.join(vibe_core::manifest::Manifest::FILENAME).exists();` *before* planning, and after `plan` is constructed (before preview/write), call `super::sdd_onboarding::seed_manifest(args, &mut plan, !existed && source.is_none())?;`.
   - `seed_manifest` ONLY acts when ALL hold:
     - `eligible` (`!existed && source.is_none()`, so existing manifests, interactive stealth, and overlay/isolated stealth are skipped!)
     - `plan.role == InitType::Project`
     - `!args.detect_stack && args.from_flow.is_none() && !super::stealth::has_stealth_flags(args)`
     - `!args.no_sdd_flow && !args.no_registry`
     - `args.registry.is_some() || args.registry_url.is_some() || std::env::var_os("VIBE_NO_DEFAULT_REGISTRY").is_none()` (CRITICAL: `UserScratch::vibe()` in all existing offline CLI tests sets `VIBE_NO_DEFAULT_REGISTRY=1`, so 100% of existing `cli_init*` / `cli_lifecycle_presets*` tests keep `requires.packages == []` unless `--registry` or `--registry-url` is explicitly passed!)
   - When active, inspect `super::process_plan::mode(args)`:
     - `Mode::Classic`: do nothing.
     - `Mode::Vibesdd`: set `project.process = Some("vibesdd".into())` (if `None`) and push `vibe_core::PackageRef::parse("flow:org.vibevm.sdd/vibesdd")?` + `vibe_core::PackageRef::parse("flow:org.vibevm.sdd/bounded")?` into `plan.manifest.requires.packages` (avoiding duplicates).
     - `Mode::Openspec`: push `flow:org.vibevm.sdd/vibeopenspec` + `flow:org.vibevm.sdd/bounded`.
     - `Mode::Speckit`: push `flow:org.vibevm.sdd/vibespeckit` + `flow:org.vibevm.sdd/bounded`.
   - Also if `args.registry` or `args.registry_url` was passed to `vibe init` (without `--from-flow`), make sure `resolve_registry_sections(args)` / `vibe.toml` behavior in existing tests isn't broken (note `vibe install --registry <dir>` can pass `--registry` at install time, or check how `resolve_registry_sections` already handles `--registry-url`).
2. **`vibe install` post-durability bootstrap & skill projection (`install/mod.rs`, `install/direct.rs`, `install/sdd_projection.rs`, `init/from_flow.rs`, `GF-03`):**
   - CRITICAL GATE (`GF-03`): Hand-authored manifests in `trinity_w1_vibesdd`, `trinity_w2_openspec`, `trinity_w3_speckit`, `transition.py`, and host `/data/git/vibevm/vibe.toml` have `project.process_mode == None` and assert **no** auto-projected skills on `vibe install`, whereas `vibe init` **always** writes `process_mode = "vibesdd" | "openspec" | "speckit"`! Also `from_flow.rs` calls `install::run_direct` *before* running `vibe_workspace::bootstrap::apply` (which errors on `target-exists` if `principles.xml` was already created!).
   - Therefore:
     1. Thread a clean boolean (or dedicated entry helper, e.g. `run_direct_from_flow` / field on `DirectOptions`) from `from_flow.rs` so `sdd_projection` does NOT run `[bootstrap].files` during `from_flow`'s inner install (after `from_flow`'s `bootstrap::apply` finishes, `from_flow` MAY run skill projection if `process_mode` is set, or leave `from_flow` behavior 100% backward-compatible with `cli_init_from_flow.rs`!).
     2. Gate `sdd_projection::after_install` strictly on:
        `root_manifest.project.as_ref().and_then(|p| p.process_mode).is_some_and(|m| matches!(m, ProcessMode::VibeSdd | ProcessMode::OpenSpec | ProcessMode::SpecKit))`!
     3. Inside `sdd_projection::after_install` (when gated ON):
        - **Idempotent `[bootstrap].files`:** For each locked `org.vibevm.sdd/*` flow package in the workspace lockfile that declares `[bootstrap].files`, check if each target path already exists in `project_root`; ONLY apply bootstrap when target files do not exist yet (skip existing targets without error!).
        - **Project-scope SDD skill projection (`.claude/skills/` + `.agents/skills/`):** Find all locked packages in `vibe.lock` with `group.as_str() == "org.vibevm.sdd"` whose installed `vibe.toml` declares non-empty `skills`. If any exist:
          - First call `vibe_agent_projection::reconcile_vanished_project_skill_bindings(&project_root)` (ignoring/reporting benign no-ops cleanly) so renamed/removed skills from an upgraded `org.vibevm.sdd` slot are pruned!
          - Build target agent list: always include `Agent::ClaudeCode` (`.claude/skills/`) and `Agent::Codex` (`.agents/skills/`, which serves Antigravity, Codex, and OpenCode!), plus `Agent::OpenCode` if `project_root.join(".opencode").is_dir()`, `Agent::QwenCode` if `project_root.join(".qwen").is_dir()`, and `Agent::Pi` if `project_root.join(".pi").is_dir()`.
          - Note `Agent::parse_filter` accepts ONE agent name per call and `DeclaredSkillFilter::with_provider` accepts ONE provider coordinate (`org.vibevm.sdd/<name>`)! Construct `DeclaredSkillFilter` per `org.vibevm.sdd` skill-bearing package × target agent (or with `agents: Some(target_agents)` if `DeclaredSkillFilter` exposes it directly — check `pkgskill/projection.rs`!) and call `prepare_declared_skill_projection(&project_root, &filter, Scope::Project)?.install(false)`!
3. **Dynamic `vibe-workflow` skill verification (`crates/vibe-workflow/src/diagnose.rs`):**
   - Delete `const SKILLS: [&str; 6]` (lines 456–463) and at line 556 set `let mut current = !m.skills.is_empty();`. Keep `0` raw `std::fs` calls in `crates/vibe-workflow` and keep `diagnose.rs < 600` lines!

#### Mandatory Verification Before Committing
Run and verify all pass:
1. `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_init_sdd_onboarding` — include at least 4 tests:
   - `vibe_init_with_registry_seeds_vibesdd_and_install_bootstraps_and_projects_skills`
   - `vibe_init_openspec_and_speckit_with_registry_seed_and_project_skills`
   - `vibe_init_no_sdd_flow_or_classic_or_no_default_registry_skips_seeding`
   - `diagnose_reaches_l7_after_zero_config_init_and_install`
2. `cargo test --locked -p vibe-cli --test cli_init --test cli_init_from_flow --test cli_init_detect --test cli_lifecycle_presets --test cli_lifecycle_package`
3. `cargo test --locked -p vibe-cli --test trinity_w1_vibesdd eco06_vibesdd_elevation_no_verdict_and_hygiene`
4. `cargo test --locked -p vibe-workflow --test diagnose_distinguishes_consumer_domains`
5. `cargo check --locked --workspace --all-targets` and `cargo check --locked --target x86_64-pc-windows-gnu -p vibe-cli -p vibe-workflow`
6. Scoped `rustfmt --edition 2024 --check` on all touched `.rs` files, `wc -l` `< 600` on EVERY touched `.rs` file (especially `init/mod.rs` and `install/direct.rs` and `diagnose.rs`!), `cargo xtask fs-guard check` (0 stale, 0 violations), `cargo xtask conform check` (0 new findings).

Commit cleanly on `sdu/SDU-01b` (no AI attribution, no push) and report commit SHA, exact per-file line counts, and test totals.
Placement: this machine (local), the user named it.
