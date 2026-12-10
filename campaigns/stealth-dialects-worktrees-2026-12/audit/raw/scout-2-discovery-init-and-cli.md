# Scout 2 — discovery, init and CLI audit

Baseline verified by `git rev-parse HEAD`: `a11688fd21ed545353bd4f9d51bfd32e62f8665f`. Read-only source inspection; no builds, tests, product edits or commits. Read campaign VISION first. Citations are repository-relative physical source lines at that baseline. Recommendations below are proposals, not existing behavior or verified fixes.

## 1. Four Process Modes: current representation and recommendation

**Observed: there is no durable Classic versus VibeSDD discriminator today.** Ordinary init creates a project with `epoch = 1`, `process = None`, `sources = None` (`crates/vibe-cli/src/commands/init/root_role.rs:261–278`). Both native SDD and legacy projects use that manifest family. The standard scaffold creates boot/flows/feats/stacks/common/modules, not changes (`crates/vibe-cli/src/commands/init/mod.rs:390–404`). Native changes are created later under the configured spec root plus `changes` (`crates/vibe-cli/src/commands/change/new.rs:155`; `crates/vibe-core/src/manifest/change/mod.rs:186`). Directory presence therefore records use, not a reliable project mode. The same `00-core.md` template is used by ordinary and dialect init (`crates/vibe-cli/src/commands/init/helpers.rs:259–260`); it contains generic project/boot/conflict prose, not a native-SDD mode marker (`crates/vibe-cli/templates/boot-00-core.md:1–20`).

PROP-086 adds default group and usable native authoring commands, not a VibeSDD flag (`vibevm/vibespecs/common/PROP-086-native-sdd-foundation.xml:5–14`). In particular, preserve old manifests without group: its compatibility requirement explicitly says they still round-trip unchanged (line 14).

Current dialect representation is a `[[project.sources]]` row: `interpretation="dialect"`, `media="text/markdown"`, `role="spec"`, `loading="scan"`, dialect/edition/mount; OpenSpec uses directory `openspec`, dialect/mount `openspec`, edition `2.2`; SpecKit uses directory `.`, dialect/mount `speckit`, edition `1.4` (`crates/vibe-cli/src/commands/init/dialect.rs:29–55`). OpenSpec scaffold: `openspec/specs`, `openspec/changes/archive`, `openspec/config.yaml`; SpecKit: `specs`, `.specify/memory/constitution.md` (same file, lines 31–45). The preset replaces absent sources with that row and requires exact equality on re-init (lines 81–91).

**Do not use `[project].process = "classic"` or even automatically write `"native"` as the mode switch.** This existing key is a default *change process* (`crates/vibe-core/src/manifest/project.rs:66–68`). PROP-088 selects change metadata first, project process second, then implicit native/spec-driven/core; implicit selection bypasses authored files, whereas explicit `native` can select an authored project/flow definition before the built-in (`vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml:15–18`). Thus writing `process="native"` changes semantics even when it looks redundant. Flow init also owns this key when bootstrap supplies a default (same spec, line 35).

Recommended additive representation:

| Process Mode | Proposed new project metadata | Existing semantic sources | Scaffold |
|---|---|---|---|
| VibeSDD (new-init default) | `process_mode = "vibesdd"` | Retain ordinary native/legacy source policy unless separately requested | Existing native tree plus native-SDD guidance; create changes lazily or explicitly as a scaffold convenience |
| VibeVM Classic | `process_mode = "classic"` | Preserve existing source policy and existing workflow capabilities | Current scaffold and generic boot guidance |
| OpenSpec + VibeVM Extensions | `process_mode = "openspec"` | Existing OpenSpec 2.2 source row | Existing OpenSpec directories, at resolved anchor |
| SpecKit + VibeVM Extensions | `process_mode = "speckit"` | Existing SpecKit 1.4 source row | Existing `.specify` and `specs`, at resolved anchor |

Use an optional closed enum, omitted on serialization when absent. Missing metadata must keep legacy runtime behavior and round-trip bytes/meaning; for display, recognize an unambiguous supported dialect row, otherwise call it legacy/native-unclassified rather than claiming historical intent. Re-init must not silently migrate an existing project. Treat the new mode as authoring preference/scaffold/boot guidance, not a prohibition on native changes in Classic. Validate explicit dialect-mode/source-row contradictions; retain support for authored mixed-source manifests rather than forcing them into one inferred mode. A `process_mode` key is **not currently accepted**: project has `deny_unknown_fields` (`crates/vibe-core/src/manifest/project.rs:45`). This requires schema/model/spec work outside the CLI, and old binaries will not necessarily read new manifests.

For stealth dialects add `anchor="project"|"target"` to source rows, defaulting absent to project. Current closed source wire schema has no anchor (`crates/vibe-core/src/manifest/source_descriptor/mod.rs:154–179`). Keep dialect `directory` relative, never encode machine-specific source checkout paths in the portable manifest. OpenSpec directory stays `openspec`, SpecKit directory stays `.`; only the runtime anchor changes. No change to existing `process` resolution and no rewrite of legacy sources is the lowest-regression path; zero regression still requires verification.

## 2. Init control flow and wizard integration

The bug is statically clear: `--dialect` has conflicts only with detect-stack/from-flow, not stealth (`crates/vibe-cli/src/cli/init.rs:87–93`). `init::run` determines project mode and rejects package/group dialect use at `crates/vibe-cli/src/commands/init/mod.rs:58–79`; computes positional/path target at lines 103–131; sets TTY eligibility at 171–175; then **returns** from the dialect branch at 177–192. Ordinary stealth dispatch is later at 221–223 and is unreachable in that invocation. `dialect::Preset::plan` only receives one root and checks/scaffolds dialect input there (`crates/vibe-cli/src/commands/init/dialect.rs:58–112`, `128–150`). `write_project` likewise invokes scaffold with its own Vibe project path (`crates/vibe-cli/src/commands/init/mod.rs:492–496`). Therefore `--dialect ... --stealth --source-dir S --vibe-dir V` currently bypasses S/V handling and writes/validates against positional/path (or cwd).

Existing stealth path: flags force stealth at `crates/vibe-cli/src/commands/init/stealth.rs:18–23,66–84`; wizard first chooses in-repo/stealth (87–108), then cwd role/source/custom Vibe directory/alias (117–255). `run_stealth` reserves a slot, adopts an existing external project or calls ordinary `create_project`, and finally publishes binding (286–339). The adopted branch currently checks initialization only, not a requested mode/dialect (303–311). `--source-dir` currently implies stealth through `has_stealth_flags`, even though its help describes a target path (CLI init lines 176–179). Preserve that documented-era behavior or explicitly define the new general root-selection semantics.

Recommended composition: first resolve root role and source/Vibe placement; then a single immutable process plan; then preflight all paths/manifests; finally publish scaffold/binding. Replace the early dialect return with a preset passed through normal **and** stealth creation. Pass both `vibe_root` and `target_root`; derive dialect root from anchor. Ensure preview does not call mutating reservation/publication. Preserve current package/group and detect-stack/from-flow restrictions until those combinations have a defined contract; they also currently bypass ordinary stealth dispatch (`init/mod.rs:195–222`).

CLI: add `--process-mode vibesdd|classic|openspec|speckit`; retain `--dialect openspec|speckit` as compatibility spelling. Matching simultaneous values may be accepted, contradictory values must refuse before writes. Add `--stealth-specs isolated|overlay`, valid only for a stealth dialect project, mapping to project/target anchor. An explicit choice wins; unattended behavior must be deterministic and reported. Do not silently overwrite an adopted project's mode or sources.

Wizard: after obtaining the actual source path, show the four-way Process Mode list (VibeSDD default), then the two-way stealth-specs choice only for stealth external dialects. Read existing source markers under **source_dir**, not cwd or the slot: `openspec/` suggests OpenSpec overlay; `.specify/` and/or `specs/` suggests SpecKit overlay, but lone `specs/` is weak evidence and should be shown as such. Both dialect families or unsafe markers require explicit choice, never guessing. Detection should suggest/default, not mutate or import. Explicit CLI answers suppress corresponding prompts. Existing source content should be adopted without replacing real team config/constitution; today's preset rejects any seed bytes different from its tiny template (`init/dialect.rs:96–102,141–147`), so simple routing alone does not implement brownfield overlay.

Add bilingual `InitField::ProcessMode` and `InitField::StealthSpecs` entries with EN/RU labels and F1 articles. Existing mechanism is `InitField`, `label`, `article` (`crates/vibe-cli/src/commands/init/help.rs:7–27,43–44,90–92`) and `choose_with_help` (`crates/vibe-cli/src/commands/init/stealth.rs:101–106`; `crates/vibe-cli/src/commands/init/prompts.rs:137–145`). Explain native change workflow versus Classic conventions, OpenSpec/SpecKit interoperability, and exactly which tree owns authored dialect files; rename current vague “Project mode” storage label to avoid confusing it with Process Mode (`init/help.rs:45`).

## 3. SelectedWorkspace, bound target, fallback and exclusions

Current `SelectedWorkspace` carries workspace, canonical exact selected root, and authored relative node identity (`crates/vibe-workspace/src/discovery.rs:38–46`). `discover_selected` canonicalizes once, discovers, and requires that exact input to map to a node (130–144). `discover_canonical` walks to nearest manifest, loads topmost enclosing workspace containing it, otherwise standalone (192–238). Ordinary existing non-node subdirectories are intentionally rejected, even though lower-level discovery finds an ancestor (107–111,134–139).

**Yes, it can carry `bound_target: Option<PathBuf>`**, but that is an additive API change, not enough by itself. Keep selected_root pointing to the out-of-tree *manifest* node and selected to its authored node identity; store the active source checkout/worktree top in bound_target, not Git common-dir and not the original nested invocation directory. `Repository` already separates common and top and exposes selected_dir (`crates/vibe-workspace/src/user_project/stealth.rs:58–86`). Binding identity deliberately uses common-dir plus node `.` (74–82), which lets two worktrees share the declaration but does not choose which worktree supplies overlay input.

Fallback should occur only after a no-manifest-in-ancestors result, not on all errors. Keep ordinary manifest precedence, selected-non-node refusals and malformed manifest failures. Resolve settings without creating them; only enabled stealth rows match; external location and disjointness/initialized-root checks already exist (`crates/vibe-workspace/src/user_project/stealth.rs:95–125`). `resolve_stealth_override_for_path` returns only the Vibe root, so capture the target repository top from the same resolution context instead of rediscovering it later. Non-Git/no binding should preserve the original no-manifest error; malformed/unavailable enabled binding must remain actionable, not become success or silent fallback. The nearest-manifest helper currently uses `is_file` (discovery.rs:281–297): beware treating malformed filesystem entries as absence when adding fallback. A strict no-follow existence/error check is safer than an indiscriminate error catch.

Locations are either slot or explicit `location.toml` root; both together, pointer chains and relative pointers refuse (`crates/vibe-workspace/src/user_project/location.rs:31–60,64–89`). Binding model validates uniqueness/schema/identities before selecting (`crates/vibe-workspace/src/user_project/bindings.rs:60–93`) and resolves via location at 121–123. Preserve these boundaries.

Commands immediately gaining *root selection* through shared discovery:

- `change list/show/check`, plus apply/close/pin/review through selected: `crates/vibe-cli/src/commands/change/mod.rs:45–74`, `apply.rs:12`, `close.rs:11`, `pin.rs:13`. New/native writing verbs use `home::change_home` (`change/home.rs:15–26`).
- coverage (`crates/vibe-cli/src/commands/coverage.rs:14`), units (`commands/units.rs:19`), requirements (`commands/requirements.rs:53`), dialect checks (`commands/dialect.rs:88`), extensions analysis (`commands/extensions_analyze.rs:72`), flow bootstrap (`commands/flow.rs:40`), prompt resolution (`commands/prompt/resolve.rs:34`).
- `where` selection through `crates/vibe-workspace/src/where_ctx/position.rs:33` and `where_ctx/layers.rs:43–54`; however code-position and optional-layer identity must use the bound target where appropriate rather than the Vibe root (layers.rs:47–52,64–82). Merely resolving the slot does not prove complete reverse-location correctness for overlay input.

Not automatically complete: `check` has its own exact-manifest root guard (`crates/vibe-cli/src/commands/check.rs:280–291`); install imports orchestrator resolution (`commands/install/mod.rs:75–79`) and resolves before lease/snapshot (`install/direct.rs:76–90`), whose guard is likewise exact-path (`crates/vibe-orchestrator/src/install/inputs.rs:82–93`). Facts resolves cwd through commands' exact guard (`commands/facts.rs:113–116`, `commands/mod.rs:14–25`), then uses Workspace::discover elsewhere. `spec new/fmt` invokes discovery but has already opened the requested SafeFS root and explicitly rejects differing discovered identity (`commands/spec/target.rs:232–257`): resolve selection before acquiring the final Vibe-root handles, preserving no-follow checks. `spec compose` is a separate file-based composition operation, not a project-root authoring route (`commands/spec/mod.rs:10–15`; `cli/spec.rs:20–55`).

Full overlay support must thread bound_target through semantic readers/writers and materialization, not just add a field. In particular OpenSpec pin writes directly under selected.selected_root today (`commands/change/pin.rs:25–28`); overlay pin must instead use the validated source row anchor. Apply/close delegate to requirements with SelectedWorkspace (`change/apply.rs:78`; `change/close.rs:18`), so downstream changes are required there. Native ChangeHome drops all target information today (`change/home.rs:8–13,22–26`). Per-worktree lowered mirrors must be keyed by active target identity so two worktrees cannot share one mutable mirror by accident.

**Explicit exclusions:** init creation/adoption must remain literal and must not silently redirect to an existing bound project. User override bind/status/control/materialize-local must retain target repository identity and cannot use a fallback that turns it into the override's identity. This is a transitive hazard: `commands/user_override.rs:25–26` calls prompt selection, whose resolution uses discover_selected; its Git identity comes from the resulting node (29–41). Existing control path specifically refuses to turn malformed ordinary projects into Git-only selection (66–85). Introduce a strict discovery entry or explicit policy for these callers before changing the default. Keep `Workspace::load`, supplied-manifest discovery and internal install-node discovery strict to preserve exact snapshot semantics (`discovery.rs:147–178,181–186`; `crates/vibe-workspace/src/install/dialect_mirror.rs:69`). Do not blindly change Workspace::discover everywhere.

## 4. Dialect-aware redirect and STEALTH-BOOT

Current renderer has only `root: &Path`, emits generic boot reads and “edit source files in this repository,” and never reads the manifest (`crates/vibe-workspace/src/user_project/stealth.rs:260–278`). Materialize knows worktree top but passes only root (282–293). Launch write_lane also receives only the Vibe source_root and writes one shared `boot/local/STEALTH-BOOT.md` ( `crates/vibe-cli/src/commands/agent/launch/stealth_boot.rs:48–64`).

Recommend a fallible renderer `render_stealth_redirect(vibe_root, target_root) -> Result<String>` or a renderer over a prevalidated manifest/selection snapshot. Read `vibe_root/vibe.toml` once; use durable mode metadata plus actual source rows/anchors, preserving a truthful legacy/mixed-source description when no unique mode exists. Refuse invalid anchor or absent required target; never emit confident wrong-tree instructions after a parse error. Resolve against held validated roots and preserve managed-header ownership checks.

The concise output should explicitly state:

1. Process Mode and dialect edition; source checkout absolute path; Vibe project absolute path.
2. Isolated: edit OpenSpec at `<vibe_dir>/openspec/`; or SpecKit at `<vibe_dir>/specs/` and `<vibe_dir>/.specify/`. Do not create dialect files in `<target_dir>`.
3. Overlay: edit OpenSpec at `<target_dir>/openspec/`; or SpecKit at `<target_dir>/specs/` and `<target_dir>/.specify/`. Do not create dialect files in `<vibe_dir>`. This target is the currently selected checkout, not another branch's worktree.
4. Vibe manifest/boot/native authored specs/dependencies are under `<vibe_dir>`; generated lowered mirrors and vibedeps are never hand-edited. Read STATIC then INDEX as current renderer specifies. Native/Classic modes should name their native specs root without inventing external dialect directories.

Use actual source-row directories rather than hard-coding preset paths for existing custom manifests. Pass target top from materialize and launch callers. **Concurrency trap:** adding target-specific bytes to the current single shared STEALTH-BOOT.md makes launches from two worktrees overwrite each other's injected lane. Give lanes a per-target identity location (and per-target mirrors) or deliver immutable per-launch content; this follows directly from the shared filename at stealth_boot.rs:59–62 and common-dir binding at workspace stealth.rs:74–82. Ensure read-access grants cover both needed roots; existing access flag selection is at stealth_boot.rs:26–45.

## 5. Explicit source/Vibe directory parity

Recommended shared CLI selection value: canonical Vibe node + optional canonical source checkout + provenance, resolved once. `--vibe-dir` selects the exact Vibe manifest; `--source-dir` selects the exact active checkout; existing `--path` remains compatible as the original project/start selector. Define conflicts when explicit path options disagree; use a supplied pair without requiring persistent binding, after containment/safety validation. A target-anchored row without an unambiguous target must refuse, never infer from some other checkout sharing the binding.

| Surface | Existing wiring | Needed work |
|---|---|---|
| check | `--path`, `--global` (`cli/inspect.rs:170–180`); exact root resolver | Add pair/shared selection; global mode must remain personal-project selection with incompatible source options rejected |
| change | Each verb owns path (`cli/change.rs:50,57,74,93`; write verbs in CLI child modules) | Add/flatten shared pair across **all** verbs, retaining IDs/body/payload path semantics; carry target into home and dialect writers |
| install | `--path` (`cli/pkg.rs:250`); orchestrator snapshot/lease pipeline | Add pair before lease/snapshot and preserve it through preview, direct install, selected-world construction and mirror rendering; changing discover_selected alone is ineffective |
| spec new/fmt | `--path` (`cli/spec.rs:70,89`) | Add pair, select Vibe root before held-root admission; native relative spec paths remain under Vibe specs, never arbitrary target files |
| spec compose | Explicit base/layer/output file paths (`cli/spec.rs:20–55`) | Preserve standalone file semantics; no automatic stealth remapping of arbitrary input paths |
| where | `--path` (`commands/where_cmd.rs:22–30`) | Add pair and use target for code positions, anchor-aware dialect source locations and binding identity |
| agent | Pair already parsed (`commands/agent/launch/request.rs:73–78`), source target selected (`launch.rs:107–112`), explicit Vibe > in-repo > stealth binding (`launch.rs:66–95`) | Reuse typed selection and target-aware lane; test precedence compatibility |
| wt agent | Pair already used (`commands/wt/agent.rs:189–194,216`, final target passed to resolver at 467) | Preserve explicit Vibe root while binding overlay to the **final selected/created worktree**, not donor/origin cwd |
| init | Pair already declared (`cli/init.rs:164–179`) | Integrate it before dialect plan; support pair in normal wizard/CLI planning with explicit compatibility rules |
| coverage / facts | coverage path uses discovery (`commands/coverage.rs:14`); facts uses cwd only (`commands/facts.rs:113–116`) | coverage add shared pair; facts needs path and pair entry plumbing, then selection propagation rather than ambient cwd |

CLI paths in this table are under `crates/vibe-cli/src/`. Do not globally swap commands::resolve_project_root without auditing its unrelated mutating consumers. Do not broaden spec SafeFS admission merely to make redirection pass.

## 6. Line budgets and affected tests

Physical counts below are computed from the existing files, including comments/blank lines; strict budget is **fewer than 600** (599 maximum). Scope includes every requested workspace file, every file in the requested change/check/install/spec/facts command modules, and additional CLI/workspace selection/boot files identified above. Existing test-file counts are recorded as context, not a recommendation to edit all of them. `init/mod.rs` is already 587 lines: only 12 lines of headroom under this rule; new process planning should be extracted. All 102 inventoried files are currently below 600 lines. New shared selection/process modules have no baseline count.

### Count inventory

| File | Physical lines | Budget |
|---|---:|---|
| crates/vibe-cli/src/cli/agent.rs:1 | 101 | 498 available |
| crates/vibe-cli/src/cli/change/op.rs:1 | 119 | 480 available |
| crates/vibe-cli/src/cli/change/write.rs:1 | 110 | 489 available |
| crates/vibe-cli/src/cli/change.rs:1 | 94 | 505 available |
| crates/vibe-cli/src/cli/init.rs:1 | 251 | 348 available |
| crates/vibe-cli/src/cli/inspect.rs:1 | 188 | 411 available |
| crates/vibe-cli/src/cli/pkg.rs:1 | 594 | 5 available |
| crates/vibe-cli/src/cli/spec.rs:1 | 90 | 509 available |
| crates/vibe-cli/src/commands/agent/launch/request.rs:1 | 152 | 447 available |
| crates/vibe-cli/src/commands/agent/launch/stealth_boot.rs:1 | 103 | 496 available |
| crates/vibe-cli/src/commands/agent/launch.rs:1 | 598 | 1 available |
| crates/vibe-cli/src/commands/change/answer.rs:1 | 90 | 509 available |
| crates/vibe-cli/src/commands/change/apply.rs:1 | 151 | 448 available |
| crates/vibe-cli/src/commands/change/ask.rs:1 | 91 | 508 available |
| crates/vibe-cli/src/commands/change/close.rs:1 | 48 | 551 available |
| crates/vibe-cli/src/commands/change/dialect.rs:1 | 51 | 548 available |
| crates/vibe-cli/src/commands/change/home.rs:1 | 28 | 571 available |
| crates/vibe-cli/src/commands/change/mod.rs:1 | 217 | 382 available |
| crates/vibe-cli/src/commands/change/new.rs:1 | 188 | 411 available |
| crates/vibe-cli/src/commands/change/op.rs:1 | 136 | 463 available |
| crates/vibe-cli/src/commands/change/pin.rs:1 | 94 | 505 available |
| crates/vibe-cli/src/commands/change/questions.rs:1 | 101 | 498 available |
| crates/vibe-cli/src/commands/change/rebase.rs:1 | 198 | 401 available |
| crates/vibe-cli/src/commands/change/review.rs:1 | 37 | 562 available |
| crates/vibe-cli/src/commands/check/tests.rs:1 | 58 | 541 available |
| crates/vibe-cli/src/commands/check.rs:1 | 350 | 249 available |
| crates/vibe-cli/src/commands/coverage.rs:1 | 40 | 559 available |
| crates/vibe-cli/src/commands/facts/selected/tests.rs:1 | 175 | 424 available |
| crates/vibe-cli/src/commands/facts/selected.rs:1 | 286 | 313 available |
| crates/vibe-cli/src/commands/facts.rs:1 | 512 | 87 available |
| crates/vibe-cli/src/commands/init/app.rs:1 | 314 | 285 available |
| crates/vibe-cli/src/commands/init/detect.rs:1 | 194 | 405 available |
| crates/vibe-cli/src/commands/init/dialect.rs:1 | 177 | 422 available |
| crates/vibe-cli/src/commands/init/doc/tests.rs:1 | 326 | 273 available |
| crates/vibe-cli/src/commands/init/doc.rs:1 | 541 | 58 available |
| crates/vibe-cli/src/commands/init/from_flow.rs:1 | 180 | 419 available |
| crates/vibe-cli/src/commands/init/help.rs:1 | 367 | 232 available |
| crates/vibe-cli/src/commands/init/helpers.rs:1 | 573 | 26 available |
| crates/vibe-cli/src/commands/init/kinds.rs:1 | 167 | 432 available |
| crates/vibe-cli/src/commands/init/mod.rs:1 | 587 | 12 available |
| crates/vibe-cli/src/commands/init/package.rs:1 | 458 | 141 available |
| crates/vibe-cli/src/commands/init/prompts.rs:1 | 212 | 387 available |
| crates/vibe-cli/src/commands/init/proposal.rs:1 | 148 | 451 available |
| crates/vibe-cli/src/commands/init/root_role/group.rs:1 | 82 | 517 available |
| crates/vibe-cli/src/commands/init/root_role.rs:1 | 426 | 173 available |
| crates/vibe-cli/src/commands/init/root_role_tests.rs:1 | 296 | 303 available |
| crates/vibe-cli/src/commands/init/stack_choice.rs:1 | 71 | 528 available |
| crates/vibe-cli/src/commands/init/stealth.rs:1 | 426 | 173 available |
| crates/vibe-cli/src/commands/install/boot_delta.rs:1 | 271 | 328 available |
| crates/vibe-cli/src/commands/install/closure_diff.rs:1 | 470 | 129 available |
| crates/vibe-cli/src/commands/install/confirm.rs:1 | 468 | 131 available |
| crates/vibe-cli/src/commands/install/direct/tests.rs:1 | 369 | 230 available |
| crates/vibe-cli/src/commands/install/direct.rs:1 | 578 | 21 available |
| crates/vibe-cli/src/commands/install/draft.rs:1 | 400 | 199 available |
| crates/vibe-cli/src/commands/install/events.rs:1 | 118 | 481 available |
| crates/vibe-cli/src/commands/install/evidence/stream.rs:1 | 189 | 410 available |
| crates/vibe-cli/src/commands/install/evidence.rs:1 | 465 | 134 available |
| crates/vibe-cli/src/commands/install/flag_tests.rs:1 | 185 | 414 available |
| crates/vibe-cli/src/commands/install/global_mcp.rs:1 | 361 | 238 available |
| crates/vibe-cli/src/commands/install/mod.rs:1 | 80 | 519 available |
| crates/vibe-cli/src/commands/install/observer.rs:1 | 592 | 7 available |
| crates/vibe-cli/src/commands/install/ordinary_answers.rs:1 | 202 | 397 available |
| crates/vibe-cli/src/commands/install/preview.rs:1 | 345 | 254 available |
| crates/vibe-cli/src/commands/install/project_mcp.rs:1 | 82 | 517 available |
| crates/vibe-cli/src/commands/install/refresh.rs:1 | 116 | 483 available |
| crates/vibe-cli/src/commands/install/report/candidates.rs:1 | 124 | 475 available |
| crates/vibe-cli/src/commands/install/report/hostings.rs:1 | 189 | 410 available |
| crates/vibe-cli/src/commands/install/report/plan.rs:1 | 141 | 458 available |
| crates/vibe-cli/src/commands/install/report/tests.rs:1 | 60 | 539 available |
| crates/vibe-cli/src/commands/install/report.rs:1 | 340 | 259 available |
| crates/vibe-cli/src/commands/install/resolver/git_source_flag.rs:1 | 262 | 337 available |
| crates/vibe-cli/src/commands/install/resolver/port.rs:1 | 245 | 354 available |
| crates/vibe-cli/src/commands/install/resolver.rs:1 | 150 | 449 available |
| crates/vibe-cli/src/commands/install/trust.rs:1 | 324 | 275 available |
| crates/vibe-cli/src/commands/mod.rs:1 | 135 | 464 available |
| crates/vibe-cli/src/commands/prompt/resolve.rs:1 | 161 | 438 available |
| crates/vibe-cli/src/commands/spec/compose.rs:1 | 402 | 197 available |
| crates/vibe-cli/src/commands/spec/fmt/preflight.rs:1 | 247 | 352 available |
| crates/vibe-cli/src/commands/spec/fmt/publish.rs:1 | 195 | 404 available |
| crates/vibe-cli/src/commands/spec/fmt.rs:1 | 122 | 477 available |
| crates/vibe-cli/src/commands/spec/mod.rs:1 | 165 | 434 available |
| crates/vibe-cli/src/commands/spec/new.rs:1 | 347 | 252 available |
| crates/vibe-cli/src/commands/spec/target.rs:1 | 336 | 263 available |
| crates/vibe-cli/src/commands/user_override/external.rs:1 | 244 | 355 available |
| crates/vibe-cli/src/commands/user_override.rs:1 | 561 | 38 available |
| crates/vibe-cli/src/commands/where_cmd.rs:1 | 48 | 551 available |
| crates/vibe-cli/src/commands/wt/agent.rs:1 | 469 | 130 available |
| crates/vibe-workspace/src/discovery.rs:1 | 298 | 301 available |
| crates/vibe-workspace/src/install/dialect_mirror.rs:1 | 239 | 360 available |
| crates/vibe-workspace/src/lib.rs:1 | 449 | 150 available |
| crates/vibe-workspace/src/user_project/bindings.rs:1 | 123 | 476 available |
| crates/vibe-workspace/src/user_project/location.rs:1 | 198 | 401 available |
| crates/vibe-workspace/src/user_project/stealth.rs:1 | 347 | 252 available |
| crates/vibe-workspace/src/where_ctx/layers.rs:1 | 299 | 300 available |
| crates/vibe-workspace/src/where_ctx/phrase.rs:1 | 334 | 265 available |
| crates/vibe-workspace/src/where_ctx/phrase_tests.rs:1 | 135 | 464 available |
| crates/vibe-workspace/src/where_ctx/position.rs:1 | 203 | 396 available |
| crates/vibe-workspace/src/where_ctx/position_tests.rs:1 | 173 | 426 available |
| crates/vibe-workspace/src/where_ctx/provider.rs:1 | 60 | 539 available |
| crates/vibe-workspace/src/where_ctx/report.rs:1 | 112 | 487 available |
| crates/vibe-workspace/src/where_ctx/sources.rs:1 | 326 | 273 available |
| crates/vibe-workspace/src/where_ctx/sources_tests.rs:1 | 134 | 465 available |

### Existing regression coverage

Named tests directly exercising the seams (definitions listed below) should be retained; nothing was executed in this audit. Core discovery tests assert canonical/exact-node mapping and non-node refusal, and selected-manifest tests protect snapshot authority. Stealth integration tests cover embedded/external slots, common-dir identity across worktrees, materialize/remove and agent explicit roots. Dialect init tests cover preview, edition, idempotency and refusals. Existing spec admission tests protect root identity and no-follow behavior. Native change/apply/pin/close, OpenSpec counterparts, coverage, facts and where tests are downstream regression candidates; target-aware readers need additional overlay-specific fixtures, not just re-running isolated fixtures.

- `crates/vibe-workspace/src/lib/tests.rs:514` — `discover_selected_maps_workspace_root`.
- `crates/vibe-workspace/src/lib/tests.rs:528` — `discover_selected_maps_canonical_direct_member_and_authored_rel`.
- `crates/vibe-workspace/src/lib/tests.rs:539` — `discover_selected_maps_transitively_nested_member`.
- `crates/vibe-workspace/src/lib/tests.rs:548` — `discover_selected_refuses_existing_non_node_subdirectory`.
- `crates/vibe-workspace/src/lib/tests.rs:567` — `discover_selected_entry_alias_returns_canonical_member_and_authored_rel`.
- `crates/vibe-workspace/src/lib/selected_manifest_tests.rs:50` — `a_standalone_node_loads_from_the_snapshot_after_the_file_is_corrupted`.
- `crates/vibe-workspace/src/lib/selected_manifest_tests.rs:67` — `a_deleted_selected_manifest_still_selects_that_node`.
- `crates/vibe-workspace/src/lib/selected_manifest_tests.rs:79` — `a_selected_workspace_root_still_expands_its_members_after_corruption`.
- `crates/vibe-workspace/src/lib/selected_manifest_tests.rs:97` — `a_selected_member_comes_from_the_snapshot_and_still_finds_its_root`.
- `crates/vibe-workspace/src/lib/selected_manifest_tests.rs:125` — `a_nested_selected_member_returns_the_topmost_enclosing_root`.
- `crates/vibe-workspace/src/lib/selected_manifest_tests.rs:155` — `the_selected_clone_is_version_finalised_while_the_snapshot_stays_raw`.
- `crates/vibe-workspace/src/lib/selected_manifest_tests.rs:203` — `a_malformed_sibling_still_fails`.
- `crates/vibe-workspace/src/lib/selected_manifest_tests.rs:229` — `a_selected_nested_workspace_expands_its_own_members`.
- `crates/vibe-workspace/src/lib/selected_manifest_tests.rs:261` — `only_the_exact_canonical_node_is_overridden`.
- `crates/vibe-workspace/src/lib/selected_manifest_tests.rs:296` — `an_unrelated_ancestor_workspace_does_not_capture_the_selected_node`.
- `crates/vibe-workspace/src/lib/selected_manifest_tests.rs:329` — `a_glob_selected_member_survives_its_manifest_being_deleted`.
- `crates/vibe-workspace/src/user_project/location.rs:135` — `resolves_embedded_slot_when_manifest_lives_in_slot`.
- `crates/vibe-workspace/src/user_project/location.rs:149` — `resolves_external_project_via_location_pointer`.
- `crates/vibe-workspace/src/user_project/location.rs:167` — `refuses_ambiguous_slot_and_chained_pointers`.
- `crates/vibe-workspace/src/user_project/location.rs:193` — `refuses_relative_and_parent_traversal_pointers`.
- `crates/vibe-workspace/src/where_ctx/position_tests.rs:39` — `where_position_layers_and_spans`.
- `crates/vibe-workspace/src/where_ctx/sources_tests.rs:23` — `where_never_returns_materialization`.
- `crates/vibe-workspace/src/where_ctx/sources_tests.rs:65` — `where_never_returns_materialization_from_layer_roots`.
- `crates/vibe-workspace/src/where_ctx/sources_tests.rs:110` — `where_never_returns_materialization_for_lowered_document`.
- `crates/vibe-cli/tests/cli_stealth_override.rs:72` — `normal_git_only_controls_and_local_round_trip`.
- `crates/vibe-cli/tests/cli_stealth_override.rs:123` — `bare_database_and_two_worktrees_share_identity_not_pointers`.
- `crates/vibe-cli/tests/cli_stealth_override.rs:185` — `external_vibe_dir_uses_location_pointer_and_resolves_redirects`.
- `crates/vibe-cli/tests/cli_stealth_override.rs:247` — `vibe_init_stealth_and_agent_cli_overrides_work_end_to_end`.
- `crates/vibe-cli/tests/trinity_w0a_cli.rs:83` — `init_teaches_index_order_without_replacing_authored_core`.
- `crates/vibe-cli/tests/trinity_w0a_cli.rs:131` — `brownfield_init_appends_only_missing_boot_lock_coverage`.
- `crates/vibe-cli/tests/trinity_w0a_cli.rs:160` — `dialect_init_seeds_only_the_requested_edition`.
- `crates/vibe-cli/tests/cli_init.rs:32` — `init_creates_expected_layout`.
- `crates/vibe-cli/tests/cli_init.rs:106` — `init_is_idempotent`.
- `crates/vibe-cli/tests/cli_init.rs:138` — `init_stack_flag_sets_active_stack`.
- `crates/vibe-cli/tests/cli_init.rs:195` — `init_custom_name`.
- `crates/vibe-cli/tests/cli_init.rs:215` — `init_json_output_parses`.
- `crates/vibe-cli/tests/cli_init.rs:251` — `init_quiet_emits_single_line`.
- `crates/vibe-cli/tests/cli_init.rs:276` — `init_version`.
- `crates/vibe-cli/tests/cli_init.rs:289` — `init_package_boot_snippet_names_the_group_once`.
- `crates/vibe-cli/tests/cli_init.rs:327` — `init_default_has_no_project_registries`.
- `crates/vibe-cli/tests/cli_init.rs:360` — `init_no_registry_flag_omits_section`.
- `crates/vibe-cli/tests/cli_init.rs:384` — `init_registry_url_override`.
- `crates/vibe-cli/tests/cli_init.rs:425` — `init_registry_url_and_no_registry_conflict`.
- `crates/vibe-cli/tests/cli_init.rs:443` — `init_package_counts_regenerated_files`.
- `crates/vibe-cli/tests/cli_init.rs:512` — `vibe_check_accepts_a_valid_builtin_log_extension`.
- `crates/vibe-cli/tests/cli_init.rs:537` — `vibe_check_rejects_and_names_an_unknown_nested_extension_field`.
- `crates/vibe-cli/tests/cli_init/init_root_roles.rs:34` — `root_package_has_consumer_scaffold_and_metadata_roundtrip`.
- `crates/vibe-cli/tests/cli_init/init_root_roles.rs:88` — `root_project_can_declare_group_without_creating_package`.
- `crates/vibe-cli/tests/cli_init/init_root_roles.rs:123` — `noninteractive_group_without_type_retains_project_default`.
- `crates/vibe-cli/tests/cli_init/init_root_roles.rs:147` — `root_package_reinit_preserves_authored_files_and_role`.
- `crates/vibe-cli/tests/cli_init/init_root_roles.rs:180` — `invalid_root_identity_fails_before_scaffold_and_settings_writes`.
- `crates/vibe-cli/tests/cli_init/init_root_roles.rs:252` — `explicit_root_role_cannot_convert_existing_manifest`.
- `crates/vibe-cli/tests/cli_init/init_root_roles.rs:302` — `legacy_package_and_group_initializers_remain_nested`.
- `crates/vibe-cli/tests/cli_init/init_root_roles.rs:332` — `hyphenated_names_roundtrip_in_root_and_nested_packages`.
- `crates/vibe-cli/tests/foundation_init.rs:28` — `foundation_init_group_unnamed_roots`.
- `crates/vibe-cli/tests/foundation_init.rs:63` — `foundation_init_group_flags_and_settings`.
- `crates/vibe-cli/tests/cli_init_from_flow.rs:35` — `init_from_flow_installs_default_and_preserves_scaffold_on_refusal`.
- `crates/vibe-cli/tests/cli_init_detect.rs:60` — `detect_scan_reports_root_marker_and_writes_nothing`.
- `crates/vibe-cli/tests/cli_init_detect.rs:82` — `detect_scan_reads_one_level_below_only_without_root_marker`.
- `crates/vibe-cli/tests/cli_init_detect.rs:107` — `plan_writes_list_matches_what_init_creates`.
- `crates/vibe-cli/tests/cli_init_detect.rs:171` — `detect_apply_initializes_without_active_and_keeps_claude_text`.
- `crates/vibe-cli/tests/cli_init_detect.rs:214` — `detect_apply_refuses_existing_manifest`.
- `crates/vibe-cli/tests/cli_init_detect.rs:232` — `detect_refusal_json_carries_code_and_candidates`.
- `crates/vibe-cli/tests/cli_init_detect.rs:269` — `detect_apply_refuses_ambiguous_stack_unattended`.
- `crates/vibe-cli/tests/cli_dialect_mirror.rs:113` — `install_writes_the_mirror_and_names_a_row_with_error_diagnostics`.
- `crates/vibe-cli/tests/cli_dialect_mirror.rs:143` — `reinstall_restores_a_mirror_edited_by_hand`.
- `crates/vibe-cli/tests/cli_dialect_mirror.rs:165` — `install_refuses_before_writing_a_mirror_or_a_boot_artifact`.
- `crates/vibe-cli/tests/cli_dialect_mirror.rs:200` — `a_project_without_a_dialect_row_is_never_lowered`.
- `crates/vibe-cli/tests/cli_dialect_mirror.rs:215` — `no_ignore_rule_of_vibe_init_names_the_mirror`.
- `crates/vibe-cli/tests/cli_dialect_mirror.rs:224` — `dialect_check_reports_the_real_lowering`.
- `crates/vibe-cli/tests/cli_change_dialect.rs:166` — `list_and_show_name_dialect_changes`.
- `crates/vibe-cli/tests/cli_change_dialect.rs:221` — `check_prints_freshness_and_diagnostics_of_dialect_changes`.
- `crates/vibe-cli/tests/foundation_spec_new.rs:32` — `foundation_new_xml`.
- `crates/vibe-cli/tests/foundation_spec_new.rs:108` — `foundation_new_markdown`.
- `crates/vibe-cli/tests/foundation_spec_fmt.rs:15` — `foundation_fmt_check_xml`.
- `crates/vibe-cli/tests/foundation_spec_fmt.rs:122` — `foundation_fmt_batch_publish`.
- `crates/vibe-cli/tests/cli_coverage.rs:48` — `coverage_cli_requires_one_selector_without_a_state_exit`.
- `crates/vibe-cli/tests/cli_facts_selected.rs:93` — `selected_formats_report_and_adopt`.
- `crates/vibe-cli/tests/cli_facts_selected.rs:154` — `prefix_preserves_existing_indeterminate_and_repeat`.
- `crates/vibe-cli/tests/cli_facts_selected.rs:193` — `unavailable_or_invalid_selected_input_never_publishes_registry`.
- `crates/vibe-cli/tests/cli_facts_selected.rs:302` — `transformed_adoption_executes_existing_overlay_into_actual_output`.
- `crates/vibe-cli/tests/cli_facts_selected.rs:341` — `member_adoption_preserves_workspace_overlay_owner`.
- `crates/vibe-cli/tests/cli_facts_selected.rs:421` — `report_absent_lock_or_slot_retains_unmaterialized_compatibility`.
- `crates/vibe-cli/tests/cli_facts_selected.rs:439` — `report_present_nonregular_lock_is_not_unmaterialized`.
- `crates/vibe-cli/tests/cli_facts_selected.rs:451` — `report_present_nondirectory_slot_is_not_unmaterialized`.
- `crates/vibe-cli/tests/cli_facts_selected.rs:468` — `report_dangling_lock_is_not_unmaterialized`.
- `crates/vibe-cli/tests/cli_facts_selected.rs:481` — `report_dangling_slot_is_not_unmaterialized`.
- `crates/vibe-cli/tests/cli_facts_selected.rs:497` — `report_member_present_nonregular_workspace_lock_is_not_unmaterialized`.
- `crates/vibe-cli/tests/cli_facts_selected.rs:517` — `report_member_dangling_workspace_lock_is_not_unmaterialized`.
- `crates/vibe-cli/tests/cli_facts_selected.rs:553` — `clean_absent_workspace_lock_retains_orphan_policy`.
- `crates/vibe-cli/tests/cli_change_pin_openspec.rs:139` — `pin_writes_the_pins_file_of_an_openspec_change`.
- `crates/vibe-cli/tests/cli_change_pin_openspec.rs:187` — `a_foreign_pins_file_needs_refresh`.
- `crates/vibe-cli/tests/cli_change_apply_openspec.rs:158` — `apply_folds_an_openspec_change_and_archives_it`.
- `crates/vibe-cli/tests/cli_change_apply_openspec.rs:227` — `a_change_that_cannot_be_folded_writes_nothing`.
- `crates/vibe-cli/tests/cli_change_apply_openspec.rs:261` — `an_existing_archive_refuses_and_a_dated_name_is_kept`.
- `crates/vibe-cli/tests/cli_change_apply_openspec.rs:300` — `an_edition_without_a_patch_backend_is_not_folded`.
- `crates/vibe-cli/tests/cli_change_close_openspec.rs:143` — `close_archives_a_change_merged_by_hand_as_apply_would`.
- `crates/vibe-cli/tests/cli_change_close_openspec.rs:208` — `close_refuses_a_change_that_is_not_applied`.
- `crates/vibe-cli/src/commands/spec/mod.rs:50` — `foundation_spec_admission_legacy`.
- `crates/vibe-cli/src/commands/spec/mod.rs:77` — `foundation_spec_admission_policy_and_paths`.
- `crates/vibe-cli/src/commands/spec/mod.rs:122` — `foundation_spec_admission_links`.
- `crates/vibe-cli/src/commands/spec/mod.rs:145` — `foundation_spec_admission_linked_project_and_ancestor`.

New cases required by this audit: four-mode fresh init and unchanged legacy re-init; dialect + stealth CLI/TTY/preview parity; marker detection including ambiguous/weak/unsafe markers; brownfield overlay preserves real seed contents; normal-manifest precedence and malformed-manifest/binding refusals; strict override/init exclusions; nested source cwd discovery; explicit source/Vibe pair without persistent binding; target absent refusal; two worktrees with distinct source bytes and mirrors; concurrent target-specific boot lanes; correct-root OpenSpec pin/apply/close; spec admission against resolved held Vibe root; `--global` check isolation. These are recommendations, not claimed existing coverage.
