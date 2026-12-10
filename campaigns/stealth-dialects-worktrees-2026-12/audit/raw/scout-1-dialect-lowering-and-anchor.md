# Scout 1 — dialect lowering and anchor audit

Baseline verified by `git rev-parse HEAD`: `a11688fd21ed545353bd4f9d51bfd32e62f8665f`. Read `VISION.md` first. Static audit only: no builds, tests, commits, or product edits. Paths and line numbers below are repository-relative at that baseline. Proposed behavior is explicitly distinguished from observed behavior.

## 1. Source schema, validation, compatibility

**Observed:** `SourceDescriptor` has private selector/media/interpretation/role/loading/dialect fields (`crates/vibe-core/src/manifest/source_descriptor/mod.rs:117`). Its wire representation is `#[serde(deny_unknown_fields)]` at line 155. The complete wire keys are `file`, `directory`, `media`, `interpretation`, `role`, `loading`, `dialect`, `edition`, `mount` (lines 156–178). There is no `anchor`; supplying it currently fails deserialization.

- `file` and `directory` default to `None`, are omitted on serialization when absent, and exactly one must be present (lines 157–168, 189–193). Their explicitly supplied values must be strings (line 181).
- `media`, `interpretation`, `role`, `loading` are mandatory, with **no defaults** (lines 169–172). Interpretations are `vibe-spec`, `vibe-doc`, `commonmark`, `xml-data`, `opaque`, `dialect` (lines 45–55); roles `spec`, `documentation`, `resource` (63–69); loading `scan`, `explicit` (77–82).
- `dialect`, `edition`, `mount` default to `None`; all three are required for dialect interpretation, forbidden otherwise (173–178, 266–283). Dialect requires a directory, loading `scan`, media `text/markdown`, role `spec` (221, 285–293). The special directory `.` is accepted only for dialect rows (194–198). Other paths use `declarant_path` and reject reserved boot paths (362–375).
- Dialect names use `[a-z][a-z0-9-]*`, excluding `native`; edition is nonempty decimal components separated by dots; mounts use the same lowercase-word grammar and exclude `boot`, `changes`, `common`, `modules`, `flows`, `skills`, `examples` (294–311; `source_descriptor/mount.rs:14`, `:49`). Duplicate mounts and selectors inside any declared mirror mount are rejected (`source_descriptor/mod.rs:316–343`). Unknown syntactically valid editions parse but operational readers refuse them (`crates/vibe-workspace/src/install/dialect_mirror.rs:105–115`).

**Recommended compatible addition:** put a small `SourceAnchor` enum (`project`, `target`) in a separate module; deserialize an optional wire anchor, resolve absent to `Project`, expose an accessor, and omit `Project` when serializing. Thread it through both `TryFrom` and `From` rather than adding an unused wire key (`source_descriptor/mod.rs:185`, `:238`). Preserve all existing field rules and selection semantics. Restrict explicit target anchoring to project dialect rows at manifest/runtime validation; do not make a package dependency's source row an authority to open the caller's checkout. Existing project/native/package manifests must continue parsing and serializing without a newly emitted key; `.` must retain its existing meaning under project anchoring. Explicit `project` and absent should be semantically equal. Reject unknown anchor values and target use without an admitted target. These are additions to currently nonexistent behavior, not existing protections. Older binaries cannot parse the newly authored anchor key; compatibility here means new binaries preserve every existing valid manifest, not forward compatibility of old binaries with new syntax.

The exact eight-key dialect serialization witness already exists at `crates/vibe-core/src/manifest/source_descriptor/dialect_tests.rs:42`; retain it unchanged for absent/default anchor. The descriptor module is already 552 lines, leaving only 47 added lines under a strict `<600` cap.

## 2. Source-directory consumer inventory

`source.directory` is not a manifest struct field today: authored directory is `row.selector().path()`, while change capture stores it in `DialectSourceRead.directory` (`crates/vibe-requirements/src/change/model/dialect.rs:65`). Searching only the literal `source.directory` misses most consumers. The following inventories all direct production consumers found in the four requested crates, plus the delegated call sites and shared facts seam. Tests are listed separately below.

| Consumer | Exact sites and effect |
| --- | --- |
| Workspace host mirrors | `crates/vibe-workspace/src/install/dialect_mirror.rs:104` extracts selector; `:135` captures directory under node root; `:143` renders with it. `:118`, `:163`, `:188`, `:194` write/prune the mirror, **not authored input**. |
| Workspace dependency lowering | `crates/vibe-workspace/src/vibedeps/derived/dialect.rs:73`, `:104–121` select payload under directory and render it; `:221` compares carried marker source directory. Dependency copies require a separate package policy, not inherited target authority. |
| Workspace source-origin resolution | `crates/vibe-workspace/src/where_ctx/sources.rs:175`, `:187–200` verify marker directory and map lowered XML back to authored path under `root`. |
| Workspace tree | `crates/vibe-workspace/src/tree/v2.rs:384–412` locates mount marker, compares source directory at `:390`, reads/verifies lowered XML. |
| Generic workspace source inventory | `crates/vibe-workspace/src/vibedeps/source_policy/inventory.rs:154–165` reads all descriptor selectors, including dialect directories, to admit inventory ancestors. |
| Requirements live capture | `crates/vibe-requirements/src/change/model/dialect.rs:289–307` selects/captures source; `:322`, `:334–350` maps source paths and stores the read; `:357–364` recaptures/rechecks; `:385`, `:414` map payload/diagnostics. |
| Requirements document mount map | `crates/vibe-requirements/src/change/model/documents.rs:315–325` retains `(mount, selector path)`; `:35–36` exposes that map. |
| Requirements process selection | `crates/vibe-requirements/src/process/candidates.rs:50–79` maps OpenSpec to `changes/<name>` and SpecKit to `specs/<name>` under the selector directory, with `.` special handling; it opens the candidate at `:69`. |
| Fold planning | `crates/vibe-requirements/src/change/fold/dialect.rs:119`, `:206` make diagnostics/document source paths; `crates/vibe-requirements/src/change/fold/dialect_patch.rs:93`, `:110`, `:122`, `:145` map patch diagnostics to source directory. |
| Pin planning + actual write | `crates/vibe-requirements/src/change/pin_dialect.rs:44` reads change-relative pins from captured tree; `:88` returns node-relative pins path. **Actual write** is `crates/vibe-cli/src/commands/change/pin.rs:26–28`, opening `selected.selected_root` and writing that path atomically. |
| Apply + close actual writes | `crates/vibe-requirements/src/change/fold/dialect_apply.rs:46–51` chooses selected root and source archive path; `:89` makes authored spec paths; `:96–114` opens project, reads old closure and writes specs/closure; `:118–126` creates archive and renames the authored change; `:133` recaptures; `:142–150` rollback. `crates/vibe-requirements/src/change/close.rs:114`, `:144` plans and calls this same writer. Native close's separate selected-root writer is `:81–86`; do not accidentally redirect native closure files. |
| Historical review | `crates/vibe-requirements/src/change/review/git_base/historical_dialect.rs:18–23`, `:43–85` select historical directory/files; `:113` builds authored Git path; `:115–138` requires a historical node manifest and matching directory/dialect/edition/mount. |
| Replay layout | `crates/vibe-requirements/src/change/replay/layout.rs:345–349` carries dialect mount→directory map from frozen manifest. This is native replay metadata, not implementation of dialect replay. |
| Check mirror | `crates/vibe-check/src/checks/lowered_mirror.rs:89`, `:128`, `:141` captures/renders current source directory and compares mirror. |
| CLI dialect inspection | `crates/vibe-cli/src/commands/dialect.rs:108`, `:123–139` captures and prefixes diagnostics using selected root. |
| CLI dialect init | `crates/vibe-cli/src/commands/init/dialect.rs:31–45`, `:52` declares source directory; `:93–100` preflights seeds; `:128–139` scaffolds directories/seed under root. This is another authored-source writer besides change commands. |
| CLI native spec admission | `crates/vibe-cli/src/commands/spec/target.rs:101–104` excludes dialect directories/mounts from native editable paths. Must distinguish target-relative source paths from project-relative native paths after anchoring. |

Indirect command/capture entry points (no separate authored write hidden behind review): `crates/vibe-cli/src/commands/change/apply.rs:13`, `:78`; `change/close.rs:12`, `:18`; `change/review.rs:21–30`; `change/mod.rs:45–47` all discover selected workspace. Requirements `change/report.rs:127`, `:230`, `change/check.rs:203`, `change/op.rs:102`, `change/op/drop.rs:10` call live dialect capture. `change/evaluation.rs:280–295` picks repository root and captures, while `change/review/report.rs:189`, `:213` select history and coverage roots. Review prints a report (`change/review.rs:31–36`); it does **not** write authored dialect files.

Additional mirror-only consumers that must stay consistent: `crates/vibe-workspace/src/vibedeps/declared_read.rs:253–263` admits derived mount outputs; `crates/vibe-check/src/checks/unit_model.rs:57` excludes mounts from native parsing; `crates/vibe-requirements/src/change/evaluation.rs:250` and `change/replay/layout.rs:189` exclude mounts from native candidates. These do not independently read `source.directory`.

Critical shared seam outside the requested four crates: `crates/vibe-facts/src/scan/dialect.rs:55–77`, `:118–120`, `:320–355` lower live sources and recapture them; `:160–196`, `:242–258` consume dependency slot marker paths/origins. Fixing only the four named crates would leave facts/trace queries anchored incorrectly.

## 3. Mirror paths, discovery, and shared-worktree concurrency

**Observed physical path:** `mount_directory` returns `current_specs_root().join(mount)` (`crates/vibe-core/src/manifest/source_descriptor/mount.rs:65–66`), documented and tested as `vibevm/vibespecs/<mount>` at `:62`. The writer joins it directly to the node root (`crates/vibe-workspace/src/install/dialect_mirror.rs:117–120`, `:163–164`). There is no `.vibe/mirrors/<wt-hash>/<mount>` in this mechanism. `LOWERED.toml` schema 1 stores recipe/converter/source_directory/document hashes, not anchor or checkout identity (`crates/vibe-dialect/src/tree.rs:67–76`; `manifest.rs:258–266`).

Discovery is not one uniform XML directory scan:

- Mirror check derives that physical mount, reads regular files, then compares them to current-source render (`crates/vibe-check/src/checks/lowered_mirror.rs:105–145`).
- Tree browsing reads each declared marker and XML under the mount, validating recipe, source directory and output hash (`crates/vibe-workspace/src/tree/v2.rs:382–412`). `where` resolves a mirror XML back to source through marker and hashes (`where_ctx/sources.rs:164–201`).
- Live semantic facts lower **authored source in memory**, intentionally not trusting mutable mirrors (`crates/vibe-facts/src/scan/dialect.rs:72–95`); package slot facts use the carried markers (`:160–196`). Moving mirrors alone cannot fix live facts.
- At this baseline `vibe spec` means `new`, `fmt`, or `compose`, not a generic lowered-XML query (`crates/vibe-cli/src/commands/spec/mod.rs:10–15`). Its shared native admission excludes dialect mounts and sources (`spec/target.rs:101–114`). Do not claim `vibe spec` automatically scans a new cache directory.
- The CLI carried `specmap` generator is package-only, requires `specmap.toml`, loads its config, and calls the engine with `build(dir, &cfg)` or `build_with_scanner(dir, &cfg, ...)` (`crates/vibe-cli/src/commands/specmap.rs:78–101`, `:117–124`). Its fixture config uses `spec_roots` (`:296`). A project-only stealth manifest is explicitly skipped (`:81–85`). Therefore this entry point has no automatic target-mirror discovery; any alternate trace/specmap integration must deliberately supply resolved physical spec roots while preserving logical addresses.

**Current behavior:** literal `anchor = "target"` is rejected at parse, so overlay does not exist yet. If only source-root resolution is patched and both worktrees share one project node root, both still write the same mount. First creation is exclusive (`dialect_mirror.rs:168–176`), but an existing marker permits per-file atomic replacement followed by pruning (`:181–194`, `:213–233`), with no whole-render transaction/checkout discriminator here. **Inference:** concurrent A/B installs can overwrite each other's XML, prune the other render, leave a mixed marker/tree, and oscillate stale warnings. Sequential installs also replace each other's mirror. Atomic file writes do not isolate worktrees.

**Recommended:** separate immutable logical mount/address from physical mirror root. Keep project/default paths unchanged; for target anchoring resolve a deterministic per-checkout key and use a project-owned external cache such as `.vibe/mirrors/<checkout-key>/<mount>`. Include the actual worktree identity, not merely common Git-dir identity: the existing stealth identity is common-dir + `node="."` (`crates/vibe-workspace/src/user_project/stealth.rs:74–83`) and intentionally aliases sibling worktrees. Carry the selected target context all the way to install/check/tree/where/facts/changes/trace; never rediscover it from the shared vibe directory. Reads from the shared vibe directory alone with multiple possible targets must refuse ambiguity. Per-worktree roots solve cross-worktree collisions; concurrent writers for the same key still need serialization or a whole-tree publish contract.

## 4. OpenSpec versus SpecKit and root-directory hazards

Init presets are OpenSpec 2.2 at `openspec`, SpecKit 1.4 at `.` (`crates/vibe-cli/src/commands/init/dialect.rs:31–45`). OpenSpec area is `All` under its declared directory (`crates/vibe-dialect/src/openspec/mod.rs:28`); SpecKit area is exactly `Under("specs")` plus `.specify/memory/constitution.md` (`speckit/mod.rs:35–39`). Lowering dispatch is pure (`openspec/mod.rs:35–44`, `speckit/mod.rs:47–55`), and SpecKit feature changes live at `specs/<feature>` (`speckit/mod.rs:295–305`).

The existing walker is already area-pruned, not an unrestricted recursive walk of a large repository (`crates/vibe-facts/src/scan/dialect.rs:382–389`). Top-level `vibevm`, `.vibe`, `.git`, `target`, `node_modules` are excluded; `.git` is excluded at every depth (`crates/vibe-dialect/src/recipe.rs:216–225`). Only `.specify` ancestors needed to reach the constitution are entered (`:249–257`). Directory `.` maps to the held root with zero components (`crates/vibe-facts/src/scan/dialect.rs:337–344`), and returned tree paths stay relative (`recipe.rs:282–293`). Preserve this behavior rather than constructing `./...` identities or scanning target before filtering.

Remaining edge cases:

1. Root enumeration still lists every immediate child (`scan/dialect.rs:372–376`), though unrelated directories are not traversed. Under `specs/`, all regular files are read before parser classification; a binary/huge unrelated file there can consume resources. Nested `specs/node_modules` or `specs/target` is **not** excluded by the depth-zero skip rule, while nested `.git` is excluded (`recipe.rs:223–224`).
2. No practical per-file or total-tree cap is passed. The walker accumulates all byte vectors (`scan/dialect.rs:405–413`); `read_source_bytes_in` reaches `observe_source_in(..., u64::MAX)` (`crates/vibe-safefs/src/file/source_read.rs:101–120`). A finite two-pass read is not a useful campaign resource budget. Add explicit file count, per-file byte, total byte (and preferably depth) limits with a typed refusal, not truncation. Preserve deterministic sort/dedup (`recipe.rs:296–298`).
3. Links/special files are skipped when enumerated (`scan/dialect.rs:393–415`); held no-follow opens protect directory/file races. A linked declared source root is different from a linked descendant: `dir_if_present` must refuse that traversal. Hardlinked regular source bytes are intentionally supported by the source reader (`source_read.rs:72`); writes need their existing stricter ownership policy.
4. Target anchoring must not relocate native project specs just because SpecKit source is `.`. The native-edit exclusion at `spec/target.rs:104`, mount exclusion in capture, and displayed origin paths must use the correct authority/root. Relative `specs/...` alone is ambiguous between project and target after this change.
5. SpecKit has no OpenSpec patch backend. Preserve explicit unsupported behavior for pin/apply rather than inventing OpenSpec archive/pin semantics for its feature directories (`crates/vibe-cli/src/commands/change/pin.rs:18–21`; existing apply refusal witness `crates/vibe-cli/tests/cli_change_apply_openspec.rs:300`).

## 5. SafeFS and target authority

**Observed existing primitives:** `Project::open` requires an absolute path and walks its complete component chain with pinned no-follow opens (`crates/vibe-safefs/src/project.rs:120–138`). `subproject` derives descendant authority through held components (`:144–154`). Dialect capture currently canonicalizes the input root first, then opens it (`crates/vibe-facts/src/scan/dialect.rs:293–300`); therefore it must not be described as rejecting every originally supplied ancestor symlink—canonicalization has already resolved that spelling. Within the admitted root, held directory/source reads enforce no-follow (`:342–344`, `:399–408`).

Stealth discovery canonicalizes Git paths and distinguishes `common` from `top` (`crates/vibe-workspace/src/user_project/stealth.rs:42–72`), verifies settings disjoint from both (`:89–91`), accepts only enabled stealth bindings (`:107–115`), and verifies the resolved override root disjoint from common Git DB and selected checkout (`:117–125`). These protections exist, but that function returns only the override `PathBuf` and does not put target authority into a dialect source context. `SelectedWorkspace` contains workspace, selected_root and selected, with no bound target (`crates/vibe-workspace/src/discovery.rs:38–46`, `:130–144`).

**Missing behavior:** no target-anchored SafeFS opening exists in these readers/writers; the schema rejects anchor first. Recommended resolver returns separate held project/target roots, validated binding provenance, source anchor and per-worktree mirror key. Require an explicit valid bound target for `target`; refuse a normal in-repo project without that authority, missing/disabled/stale binding, bare repository without a checkout, ambiguous selection, overlap with vibe root or Git DB, and target identity changes during the operation. Do not silently interpret target as project/cwd/common-dir or authorize absolute paths from source rows. Apply the same root resolution before read, recapture, pin, apply, close, origin lookup and historical query, and preserve native/project storage separately.

**Existing mutation weakness to address before widening authority:** authored fold writes use SafeFS, but archive rename uses ambient `create_dir_all`/`rename` after only checking whether `changes/archive` itself is a symlink (`crates/vibe-requirements/src/change/fold/dialect_apply.rs:118–126`); rollback also uses ambient rename (`:142`). That check does not pin ancestors through rename or close a check/use race. Port archive movement to the held capability/transaction surface and test swaps; simply changing `root` to target would carry this weakness into the user's source checkout.

**History design gap:** review currently derives repository from workspace root (`change/evaluation.rs:280`), and historical dialect lookup requires a historical `vibe.toml` beside source (`review/git_base/historical_dialect.rs:115–138`). Overlay's manifest is intentionally absent from that Git history. Define how external declaration provenance is witnessed against target Git history, or emit explicit unavailable historical-base status; do not claim a verified base using today's unversioned declaration as historical evidence. Existing dialect `--against` is deliberately refused (`change/evaluation.rs:329–331`); replay layout's mount map does not change that.

## 6. Line budgets and Mode 3 witnesses

Exact newline counts from `wc -l` at the pinned baseline follow. These are the candidate production/edit seams identified by this audit, not a claim that every file must change. New resolver/anchor modules should keep logic out of nearly-full files. Every listed production candidate is currently below 600; `project.rs` has only four lines of headroom under strict `<600`.

| File | Lines |
| --- | ---: |
| crates/vibe-core/src/manifest/source_descriptor/mod.rs | 552 |
| crates/vibe-core/src/manifest/source_descriptor/mount.rs | 74 |
| crates/vibe-core/src/manifest/source_descriptor/dialect_tests.rs | 238 |
| crates/vibe-core/src/manifest/mod.rs | 287 |
| crates/vibe-core/src/manifest/project.rs | 595 |
| crates/vibe-workspace/src/discovery.rs | 298 |
| crates/vibe-workspace/src/install/dialect_mirror.rs | 239 |
| crates/vibe-workspace/src/install/dialect_mirror/tests.rs | 152 |
| crates/vibe-workspace/src/where_ctx/sources.rs | 326 |
| crates/vibe-workspace/src/tree/v2.rs | 421 |
| crates/vibe-workspace/src/vibedeps/derived/dialect.rs | 224 |
| crates/vibe-workspace/src/vibedeps/declared_read.rs | 550 |
| crates/vibe-workspace/src/vibedeps/source_policy/inventory.rs | 254 |
| crates/vibe-workspace/src/user_project/stealth.rs | 347 |
| crates/vibe-facts/src/scan/dialect.rs | 419 |
| crates/vibe-requirements/src/change/model/dialect.rs | 465 |
| crates/vibe-requirements/src/change/model/documents.rs | 420 |
| crates/vibe-requirements/src/change/fold/dialect.rs | 245 |
| crates/vibe-requirements/src/change/fold/dialect_apply.rs | 224 |
| crates/vibe-requirements/src/change/fold/dialect_patch.rs | 188 |
| crates/vibe-requirements/src/change/fold/write.rs | 227 |
| crates/vibe-requirements/src/change/pin_dialect.rs | 92 |
| crates/vibe-requirements/src/change/close.rs | 158 |
| crates/vibe-requirements/src/change/evaluation.rs | 460 |
| crates/vibe-requirements/src/change/review/report.rs | 246 |
| crates/vibe-requirements/src/change/review/git_base/historical_dialect.rs | 160 |
| crates/vibe-requirements/src/change/replay/layout.rs | 362 |
| crates/vibe-requirements/src/process/candidates.rs | 84 |
| crates/vibe-check/src/checks/lowered_mirror.rs | 161 |
| crates/vibe-check/src/checks/unit_model.rs | 131 |
| crates/vibe-cli/src/commands/dialect.rs | 233 |
| crates/vibe-cli/src/commands/init/dialect.rs | 177 |
| crates/vibe-cli/src/commands/change/mod.rs | 217 |
| crates/vibe-cli/src/commands/change/pin.rs | 94 |
| crates/vibe-cli/src/commands/change/apply.rs | 151 |
| crates/vibe-cli/src/commands/change/close.rs | 48 |
| crates/vibe-cli/src/commands/change/review.rs | 37 |
| crates/vibe-cli/src/commands/spec/target.rs | 336 |
| crates/vibe-cli/src/commands/specmap.rs | 484 |
| crates/vibe-dialect/src/manifest.rs | 330 |
| crates/vibe-dialect/src/tree.rs | 85 |
| crates/vibe-dialect/src/recipe.rs | 299 |
| crates/vibe-dialect/src/openspec/mod.rs | 171 |
| crates/vibe-dialect/src/speckit/mod.rs | 316 |

### Existing exact witnesses to retain

No witness was executed in Mode 1. Mode 3 must run the affected test modules/targets, with at least these named assertions retained:

- Core schema: `a_dialect_row_parses_and_writes_its_eight_keys_in_order` (`crates/vibe-core/src/manifest/source_descriptor/dialect_tests.rs:42`), `only_a_dialect_row_may_name_the_manifest_root` (`:67`), `every_wrong_dialect_row_is_refused_with_its_exact_message` (`:80`), `two_dialect_rows_of_one_manifest_never_share_a_mount` (`:166`), `no_row_may_lie_inside_the_mount_directory_of_a_dialect_row` (`:208`).
- Mirror unit tests: `the_mirror_holds_exactly_the_rendered_tree` (`crates/vibe-workspace/src/install/dialect_mirror/tests.rs:87`), `a_mirror_whose_row_was_removed_is_left_as_it_is` (`:115`), `an_edition_no_recipe_reads_refuses_before_anything_is_written` (`:129`), `an_authored_mount_directory_refuses_and_is_left_alone` (`:140`).
- Check tests: `a_current_mirror_and_a_node_without_dialect_rows_give_nothing` (`crates/vibe-check/src/checks/lowered_mirror/tests.rs:79`), `a_missing_extra_or_changed_file_gives_one_warning_per_row` (`:89`), `an_authored_mount_directory_and_an_unread_edition_are_errors` (`:123`). Facts: `a_dialect_row_beside_native_files_keeps_the_walk_complete` (`crates/vibe-facts/src/scan/declared/dialect_walk_tests.rs:9`).
- Requirements: `dialect_changes_are_read_into_the_model` (`change/dialect_change_cases.rs:130`), `a_link_inside_the_declared_directory_is_left_out` (`:366`); `pins_are_computed_and_written_in_canonical_form` (`change/dialect_pin_cases.rs:143`), `kept_pins_stay_and_refresh_recomputes` (`:179`); `a_fold_writes_specs_closure_and_archive` (`change/fold_dialect_apply_cases.rs:139`), `an_existing_archive_or_a_changed_file_refuses_the_fold` (`:200`), `an_archive_behind_a_link_is_never_entered` (`:241`), `a_new_capability_and_a_failed_check_after_writing` (`:262`); `a_change_merged_by_hand_is_closed_and_archived` (`change/close_dialect_cases.rs:113`), `a_change_that_is_not_applied_is_refused` (`:180`); `dialect_base_requires_historical_authored_inputs` (`change/review/git_base/historical_dialect_cases.rs:52`). Paths in this bullet are under `crates/vibe-requirements/src/`.
- CLI integration target `cli_dialect_mirror`: `install_writes_the_mirror_and_names_a_row_with_error_diagnostics` (`crates/vibe-cli/tests/cli_dialect_mirror.rs:113`), `reinstall_restores_a_mirror_edited_by_hand` (`:143`), `install_refuses_before_writing_a_mirror_or_a_boot_artifact` (`:165`), `a_project_without_a_dialect_row_is_never_lowered` (`:200`), `no_ignore_rule_of_vibe_init_names_the_mirror` (`:215`), `dialect_check_reports_the_real_lowering` (`:224`).
- CLI write targets: `pin_writes_the_pins_file_of_an_openspec_change` (`crates/vibe-cli/tests/cli_change_pin_openspec.rs:139`); `apply_folds_an_openspec_change_and_archives_it` (`cli_change_apply_openspec.rs:158`), `a_change_that_cannot_be_folded_writes_nothing` (`:227`), `an_existing_archive_refuses_and_a_dated_name_is_kept` (`:261`), `an_edition_without_a_patch_backend_is_not_folded` (`:300`); `close_archives_a_change_merged_by_hand_as_apply_would` (`cli_change_close_openspec.rs:143`), `close_refuses_a_change_that_is_not_applied` (`:208`). Last two filenames are also under `crates/vibe-cli/tests/`.
- Run existing `cli_change_dialect`, `cli_dialect`, `cli_stealth_override`, `cli_specmap_authority`, `openspec_corpus_fold` and `openspec_upstream_fold` integration targets when their corresponding routing/lowering surfaces change. Retain the native spec path/link tests at `crates/vibe-cli/src/commands/spec/mod.rs:77`, `:122`, `:145`.

### Required new witnesses (proposed names; do not exist yet)

1. `source_anchor_default_roundtrip`: old OpenSpec/SpecKit/native/package manifests, absent vs explicit project semantic equality, unchanged default serialized bytes, invalid enum/unknown key still rejected, package target refusal.
2. `target_anchor_requires_bound_checkout`: missing/disabled/ambiguous binding and in-repo unbound target all fail before reads/writes; explicit bound checkout works; no common-dir or cwd fallback.
3. `overlay_worktree_mirrors_are_isolated`: two real Git worktrees with different authored units, one external vibe root, simultaneous installs; assert different physical mirrors, each exact marker/XML digest set, no other worktree pruning, clean target Git status except explicitly requested dialect edits. Repeat sequentially and after source change/removal.
4. `anchor_queries_follow_selected_worktree`: install/check/dialect-check/tree/where/facts/trace/specmap coverage select the same A/B source and preserve logical addresses; native `spec new/fmt/compose` cannot edit dialect inputs/mirrors. Exercise invocation from target and explicit project with target selection.
5. `overlay_pin_apply_close_write_only_selected_target`: OpenSpec pin, apply, close modify only selected checkout's dialect files; project/native metadata and sibling worktree snapshots unchanged; archive collision/drift/rollback remain correct. Review and check leave both trees byte-identical.
6. `overlay_history_has_explicit_provenance`: target history with no `vibe.toml` must produce the chosen supported historical contract or explicit unavailable result, never a false verified base. Retain dialect `--against` refusal unless separately designed and authorized.
7. `speckit_dot_target_is_area_bounded`: large top-level target/node_modules/.git sentinels, nested .git, unrelated .specify files, huge/binary files inside specs, symlink files/directories/declared roots, and cap boundaries; exact admitted paths, deterministic output, explicit limit refusal, no outside byte access.
8. `target_anchor_no_follow_mutations`: source/target ancestor replacement, source symlink, archive ancestor/leaf swap, hardlink write refusal, settings/vibe/checkout/Git DB overlap; no escaped writes and complete rollback.
9. `isolated_dialects_preserve_legacy_paths`: both dialects with absent/project anchor, in-repo and isolated stealth, preserve paths and behavior; no new cache placement for legacy project anchor.

The campaign's full worktree lifecycle/UI matrix remains coordinator-owned; this report defines the dialect/root/mirror witnesses it must include. Static evidence establishes the gaps, not a passing behavioral result.
