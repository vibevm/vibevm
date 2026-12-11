# Frozen Architecture Contract — `sdd-vibe-do-2026-12` (`contract_rev = 2`, Post-Gate-F)

- **Baseline SHA:** `23cc5e649d8cb984c26f38eeecdb392bac09e54b` (`main`)
- **Gate F Incorporation:** Incorporates all 13 findings `GF-01..GF-13` from `audit/raw/gate-f-review.md`.

## 1. CLI & Engine Contracts (`SDU-01a` + `SDU-01b`)

### 1.1 `vibe change fold` + `visible_alias = "apply"` (`SDU-01a`)
- `crates/vibe-cli/src/cli/change.rs`: replace `Apply(ChangeApplyArgs)` with `#[command(visible_alias = "apply")] Fold(ChangeFoldArgs)`.
- `crates/vibe-cli/src/cli/change/write.rs`: `pub struct ChangeFoldArgs` + `pub type ChangeApplyArgs = ChangeFoldArgs;`.
- Preserve `vibe-fold-plan/1`, `vibe-fold-result/1`, wire outcome words, and `vibe-requirements` diagnostic `fix` strings.

### 1.2 `vibe specmap [--check] [--with-change <ID>]` & `xtask/src/specmap.rs` (`SDU-01a`, `GF-06`, `GF-07`)
- `crates/vibe-cli/src/cli/specmap.rs`: add `--check` (`bool`) and `--with-change <CHANGE-ID>` (`Option<String>`, `requires = "check"`).
- When `specmap.toml` is absent (`M1-D3`): both `vibe specmap`, `vibe specmap --check [--with-change]`, and `cargo xtask specmap --check [--with-change]` report skip and exit `0`.
- Without `--check` when `specmap.toml` exists: `[package]` writes `package.specmap.json` (unchanged); `[project]` builds via `vibe_trace::docscan::host_map(root, &cfg)` and writes `specmap_core::index::to_canonical_bytes(&map)` to `specmap_core::index::index_path(root)`.
- With `--check [--with-change <ID>]` (`crates/vibe-cli/src/commands/specmap/check.rs` + `xtask/src/specmap.rs`):
  - Build `host_map(root, &cfg)` and fail if `!specmap_core::ratchet::orphans(root, &map, &cfg).is_empty()`.
  - Enforce on-disk `specmap.json` / `package.specmap.json` byte-freshness **only when `--with-change` is `None`** and the map file exists on disk (`GF-07`, `SK-09`).
  - `HeldEvaluation::anchor_delta()` (`crates/vibe-requirements/src/change/evaluation.rs`):
    - On Native `AddDoc` (`r.class == "add-doc"`), insert `format!("{}#root", r.target.trim_end_matches("#root"))` (`GF-06`).
    - Walk **both** non-void `Section.id` **and** non-void inline/block `Unit.fact` IDs (in `preamble` and `Section.blocks`) across **both** `EvaluationSource::Native` and `EvaluationSource::Dialect { change, source }` (`GF-06`).
  - For `Named::Dialect` with `patch_backend == None` (`speckit/1.4`), fail if `change.diagnostics` has any `Severity::Error` and admit live section + inline `Unit.fact` anchors from `source.lowered.documents` under `<change.id>/...`.
  - Own-namespace resolution gate normalizes between `spec://{cfg.namespace}/` and `spec://{coord}/` (`SK-10`).

### 1.3 Zero-Config `vibe init` + `vibe install` & Dynamic `diagnose.rs` (`SDU-01b`, `GF-03`, `GF-04`)
- `crates/vibe-cli/src/cli/init.rs`: remove `requires = "from_flow"` from `--registry`; add `#[arg(long)] pub no_sdd_flow: bool`.
- `crates/vibe-cli/src/commands/init/sdd_onboarding.rs` invoked from `process_plan::create` when `!existed && source.is_none()` (`GF-04`), `plan.role == InitType::Project`, `!args.detect_stack`, `args.from_flow.is_none()`, `mode != Classic`, `!args.no_sdd_flow`, `!args.no_registry`, and `(args.registry.is_some() || args.registry_url.is_some() || std::env::var_os("VIBE_NO_DEFAULT_REGISTRY").is_none())`:
  - Push `PackageRef::parse(...)` for `flow:org.vibevm.sdd/{vibesdd|vibeopenspec|vibespeckit}` + `flow:org.vibevm.sdd/bounded` (and set `project.process = Some("vibesdd".into())` for `VibeSdd`).
- `crates/vibe-cli/src/commands/install/sdd_projection.rs` (mounted in `install/mod.rs`, called from `install/direct.rs` post-durability **ONLY** when `manifest.project.as_ref().and_then(|p| p.process_mode)` is `Some(ProcessMode::VibeSdd | ProcessMode::OpenSpec | ProcessMode::SpecKit)` **and** not suppressed by `from_flow::install_and_apply`, `GF-03`):
  1. Idempotently apply missing `[bootstrap].files` from installed `org.vibevm.sdd/*` flow slots.
  2. Iterate per installed `org.vibevm.sdd/*` skill provider × single-agent filter (`"claude"` -> `.claude/skills/`, `"codex"` -> `.agents/skills/`, plus `"opencode"`/`"qwen-code"`/`"pi"` only if `.opencode`/`.qwen`/`.pi` dir exists) and reconcile vanished bindings.
- `crates/vibe-workflow/src/diagnose.rs`: delete `const SKILLS` (`lines 456-463`) and set `let mut current = !m.skills.is_empty();`.

## 2. SDD Package Contracts (`1.0.16` In-Place; `SDU-02`, `SDU-03`, `SDU-04`)
- **`bounded@1.0.16` (`SDU-02`):** `rules/decomposing.md` + `rules/do-group.md` + `rules/do-group.templates.md` + `rules/routing/{DRIVER-CONTRACT,orca,subagents}.md` from `CLEAN-DO-GROUP-REFERENCE.md` (`GF-11`: zero banned `bounded.rs` tokens, zero `worker.md` 3-phrase `ECO01_OBLIGATIONS[0]` repetition).
- **`vibesdd@1.0.16` (`SDU-03`):** 11 skills (`vibe`, `vibe-{change,build,fold,inspect,adopt,do,do-group,workflow-driver}`, `openspec-to-vibesdd`, `speckit-to-vibesdd`); every file under `skills/<name>/` matched by `skill.include` (`GF-09`); `0` `unresolved_references` across the 9 non-transition flagship skills (`GF-05`); byte-identical `references/reference-workday.md` (`sha256:2ef1919940aa50097e89026bf966eb547aa5d8ed840c45c7699c514208dc4729`, `GF-11`).
- **`vibeopenspec@1.0.16`, `vibespeckit@1.0.16`, `quickplan@1.0.16` (`SDU-04`):**
  - `vibeopenspec`: `[recommends]` `quickplan@1.0.16`; `vos-neon` -> `vos-do` + `vos-do-group`; update `vos`, `vos-propose`, `vos-archive`, `vos-{bulk-archive,onboard,sync,update}` (`vibe change fold`, `GF-08`).
  - `vibespeckit`: `[recommends]` `quickplan@1.0.16`; `vsk-neon` -> `vsk-do` + `vsk-do-group`; update `vsk`; zero `vsk-neon`, `change pin`, `change fold`, `change apply`, `change close`, `coverage --change`, `vibe-change.toml`, `closure.toml` (`GF-08`).
  - `quickplan`: `steward-campaign` placed at **package-root `skills/steward-campaign/SKILL.md`** (`path = "skills/steward-campaign"`, outside `vibevm/vibespecs/`, standard YAML frontmatter, `GF-01`, `GF-02`); `steward_home.py` hardened with `--path-format=absolute` rebase `head-name` detection and `UNBORN_HEAD` after `--is-shallow-repository` (`GF-10`).

## 3. Host Refresh, Change `sdd-vibe-do-2026-12` & `1.0.16` Trinity Matrix (`SDU-05`, `GF-12`)
- Refresh host `1.0.16` materializations, author & pin `--id sdd-vibe-do-2026-12` (including `vibevm/vibespecs/design/sdd-reference-workday.xml` with verbatim `<fence lang="markdown">` story + additive `PROP-080`/`091`/`094` facts), verify `vibe specmap --check --with-change sdd-vibe-do-2026-12` and `cargo xtask specmap --check --with-change sdd-vibe-do-2026-12`, and add `crates/vibe-cli/tests/trinity_1016_do_and_ux.rs`.
