# Frozen Contract — `stealth-dialects-worktrees-2026-12`

**Baseline HEAD:** `a11688fd21ed545353bd4f9d51bfd32e62f8665f` (plus spec-anchor declaration commit before Wave 1)
**Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES`
**VibeSDD Change:** `chg-27ca394277bdda80496f9fd46b9d0fe2`

---

## 1. Core Manifest Contracts (`crates/vibe-core`)

### 1.1 `SourceAnchor` (`crates/vibe-core/src/manifest/source_descriptor/anchor.rs`)
```rust
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceAnchor {
    #[default]
    Project,
    Target,
}
```
- Wire field on `SourceDescriptor`: optional `anchor: Option<SourceAnchor>` (`#[serde(default, skip_serializing_if = "SourceAnchor::is_project")]` when normalized to `SourceAnchor`).
- **Serialization compatibility (exact):** when `anchor == SourceAnchor::Project`, the key MUST be omitted so `a_dialect_row_parses_and_writes_its_eight_keys_in_order` stays byte-identical.
- **Validation rules:**
  1. `anchor = "target"` is ONLY admitted when `interpretation == SourceInterpretation::Dialect` (refused on non-dialect rows).
  2. `anchor = "target"` is ONLY admitted on `[project]` manifests (refused on `[package]` manifests during `Manifest::validate()` — a dependency package may NEVER claim authority over a caller's source checkout).
  3. Unknown anchor spellings fail deserialization (`deny_unknown_fields` + closed enum).

### 1.2 `ProcessMode` (`crates/vibe-core/src/manifest/process_mode.rs`)
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProcessMode {
    #[serde(rename = "vibesdd")]
    VibeSdd,
    Classic,
    #[serde(rename = "openspec")]
    OpenSpec,
    #[serde(rename = "speckit")]
    SpecKit,
}
```
- Optional field on `ProjectSection`: `#[serde(default, skip_serializing_if = "Option::is_none")] pub process_mode: Option<ProcessMode>`.
- **Never** repurpose or overwrite `[project].process` (which owns PROP-088 change process resolution!).
- Absent `process_mode` preserves 100% legacy behavior and serialization.
- Validation: if `process_mode == Some(ProcessMode::OpenSpec)` and `sources` has dialect rows, at least one dialect row must be `openspec` (same for `SpecKit` -> `speckit`); contradictory explicit `process_mode` + mismatched sole dialect refuses cleanly.

### 1.3 Physical Mirror Directory Helper (`crates/vibe-core/src/manifest/source_descriptor/mount.rs`)
- Retain `mount_directory(mount: &str) -> String` returning `"vibevm/vibespecs/<mount>"` 100% unchanged for `SourceAnchor::Project`.
- Add `target_mirror_directory(checkout_key: &str, mount: &str) -> String` returning `".vibe/mirrors/<checkout_key>/<mount>"` (validated 16-char lowercase ASCII hex component for `checkout_key`).
- Freeze deletion-stable key helpers in `vibe-workspace::user_project::stealth`:
  - `checkout_key_from_canonical(canonical_target: &Path) -> String`: 16 lowercase hex chars of `SHA-256(canonical_target.as_os_str().as_encoded_bytes())` (NEVER calls `canonicalize()`, safe after worktree deletion!).
  - `exclude_owner_key_from_canonical(canonical_target: &Path) -> String`: full 64 lowercase hex chars matching `stealth.rs` `# worktree <hash>`.
  - `checkout_key(existing_target: &Path) -> Result<String>`: canonicalizes then delegates to `checkout_key_from_canonical`.

---

## 2. Bounded Dialect Capture & Target Authority (`crates/vibe-facts`, `crates/vibe-workspace`)

### 2.1 Capture Resource Limits (`crates/vibe-facts/src/scan/dialect.rs`, re-exported via `scan.rs` & `lib.rs`)
- Add explicit bounded capture limits (`DialectCaptureLimits { max_files: 4096, max_file_bytes: 2 * 1024 * 1024, max_total_bytes: 32 * 1024 * 1024, max_depth: 32 }`) enforced during `capture_dialect_tree` and `capture_dialect_tree_anchored`: exceeding any limit returns a typed error (never silent truncation!).
- Retain existing `capture_dialect_tree` signature unchanged (delegating with `target_root: None`) and add `capture_dialect_tree_anchored(project_root: &Path, target_root: Option<&Path>, row: &SourceDescriptor, limits: DialectCaptureLimits) -> Result<SourceTree>`:
  - `SourceAnchor::Project` → opens `project_root` (existing behavior).
  - `SourceAnchor::Target` → requires `Some(target_root)` (refuses `None` with explicit error naming `anchor = "target"` and `--source-dir` / bound stealth checkout!), verifies `target_root` is disjoint from `project_root`, opens via SafeFS no-follow!

### 2.2 `SelectedWorkspace.bound_target` & Stealth Discovery (`crates/vibe-workspace/src/discovery.rs`)
- Extend `SelectedWorkspace` preserving existing `selected: RelPath`:
  ```rust
  pub struct SelectedWorkspace {
      pub workspace: Workspace,
      pub selected_root: PathBuf,
      pub selected: RelPath,
      pub bound_target: Option<PathBuf>,
  }
  ```
- **Strict preservation:** `Workspace::discover_selected(start)` keeps exact existing behavior (`bound_target: None`) so `vibe init`, `vibe user override`, and all existing workspace/member tests remain 100% unaffected!
- **New explicit stealth-aware entrypoint:**
  `Workspace::discover_selected_with_stealth(start: impl AsRef<Path>, explicit_vibe_dir: Option<&Path>, explicit_source_dir: Option<&Path>) -> Result<SelectedWorkspace>`
  1. If `explicit_vibe_dir` is `Some(vibe_dir)`: load strict `discover_selected(vibe_dir)` and set `bound_target = Some(canonical(explicit_source_dir.unwrap_or(start)))` (or `None` if identical to `selected_root`).
  2. Else if `explicit_source_dir` is `Some(src)`: resolve `src` as start (try strict `discover_selected(src)`; fall back ONLY on `WorkspaceError::NoManifest` when a strict no-follow check confirms no `vibe.toml` file/dir/dangling-link/unreadable entry exists in ancestors up to Git top!).
  3. Else (only `start`): try strict `discover_selected(start)`. **ONLY** on `WorkspaceError::NoManifest` with strict no-follow confirmation that no `vibe.toml` entry exists in ancestors up to Git top (NEVER on `WorkspaceError::Manifest`, malformed `vibe.toml`, directory/symlink named `vibe.toml`, or `SelectedPathNotNode`!), check `resolve_stealth_override_for_path(&settings, start)`:
     - If enabled stealth override exists → load `discover_selected(&vibe_root)` with `bound_target = Some(repo.selected_dir().canonicalize()?)`.
     - If binding exists and is broken/unavailable → propagate that actionable error (never silent fallback!).
     - If not Git or no binding → return the original `NoManifest` error!

### 2.3 Per-Worktree Isolated Mirrors (`crates/vibe-workspace/src/install/{dialect_mirror,bootgen}.rs`, re-exported via `install.rs`)
- Retain `sync_node_dialect_mirrors` unchanged (`bound_target: None`, reconciling `SourceAnchor::Project` rows) and add `sync_node_dialect_mirrors_anchored(node_root: &Path, manifest: &Manifest, bound_target: Option<&Path>) -> Result<MirrorSyncReport>`.
- `write_host_mirrors(workspace)` (called by `bootgen.rs` and `bootgen/native_managed.rs`) reconciles ONLY `SourceAnchor::Project` rows (never failing or silently mis-reading `SourceAnchor::Target` rows when called without target authority!). Add `write_host_mirrors_for_target(workspace, bound_target: Option<&Path>)` for explicit target-anchored installs/syncs (zero process-global state!).
- For `SourceAnchor::Target` rows:
  - Requires `bound_target = Some(target)`, verifies `target` disjoint from `node_root`, computes `key = checkout_key(target)?`,
  - Acquires an exclusive persistent OS lockfile at `<node_root>/.vibe/mirrors/<key>/.mirror.lock` (opened via SafeFS no-follow ancestry) **BEFORE** capture/preflight, holding the lock across capture, atomic publication, and pruning strictly inside `<node_root>/.vibe/mirrors/<key>/<mount>/`!
  - Cleanup MUST acquire `.mirror.lock`, remove only `<mount>/` subdirectories inside `<node_root>/.vibe/mirrors/<key>/`, and NEVER unlink the active `.mirror.lock` inode!

### 2.4 Dialect-Aware Redirect, Protected Materialize & Serialized Exclude Cleanup (`crates/vibe-workspace/src/user_project/{stealth,stealth_cleanup}.rs`)
- Upgrade `render_stealth_redirect(vibe_root: &Path, target_root: Option<&Path>) -> String`:
  - Reads `vibe_root/vibe.toml` (best-effort parse; falls back cleanly to generic Stealth boot if minimal/unparsed).
  - Emits:
    1. `<!-- VIBE MANAGED STEALTH REDIRECT -->` header (preserved for ownership & removal!).
    2. Explicit Process Mode line (`VibeSDD` / `VibeVM Classic` / `OpenSpec + VibeVM Extensions` / `SpecKit + VibeVM Extensions`), Vibe project root `<vibe_root>`, and (when known) active source checkout `<target_root>`.
    3. Classic boot sequence: `STATIC.xml`/`STATIC.md` → `INDEX.md` (relative paths resolved against `<vibe_root>/`) → optional `SYSTEM.md`/`AGENT-LANE.md`.
    4. **Explicit Dialect Authoring Rules (for OpenSpec / SpecKit):**
       - **Isolated Stealth (`anchor = "project"`):** `Dialect openspec/2.2 (Isolated Stealth): all OpenSpec specs and changes live under <vibe_root>/openspec/ (or SpecKit under <vibe_root>/specs/ and <vibe_root>/.specify/). Create, edit, and read all dialect files there — NEVER create openspec/ or specs/ inside the source repository. Run vibe change / vibe check with --path <vibe_root> (or directly from the source repo).`
       - **Overlay Stealth (`anchor = "target"`):** `Dialect openspec/2.2 (Overlay Stealth): team OpenSpec specs and changes live in THIS active source checkout at <target_root>/openspec/ (or SpecKit at <target_root>/specs/ and <target_root>/.specify/). Edit dialect files in this checkout — NEVER create openspec/ or specs/ inside <vibe_root>, and never touch another worktree's specs. Lowered mirrors are cached privately under <vibe_root>/.vibe/mirrors/.`
    5. Source code editing & generated-files rule (`Edit source code in this repository; never hand-edit <vibe_root>/vibevm/vibedeps or lowered mirrors.`).
- Add `materialize_protected(repo: &Repository, root: &Path, remove: bool, protected_names: &[&str]) -> Result<LocalReport>` (`materialize` delegates with `&[]`): any redirect filename listed in `protected_names` is skipped without mutation (`skipped_unmanaged`) even if it starts with `HEADER`.
- Serialize ALL reads/writes to `<common_dir>/info/exclude` (in `materialize`, `materialize_protected`, and `cleanup_worktree_stealth_artifacts`) using a persistent common-dir OS lockfile `<common_dir>/info/.vibe-stealth-exclude.lock` (never unlinked!).
- Add `cleanup_worktree_stealth_artifacts(settings_root: Option<&Path>, common_dir: &Path, canonical_worktree_path: &Path) -> Result<()>`:
  1. Uses `exclude_owner_key_from_canonical(canonical_worktree_path)` (NO `canonicalize()`!) under the common-dir exclude lock to remove ONLY that worktree's `# worktree <64-hex>` section from `<common_dir>/info/exclude` (preserving sibling worktrees and unmanaged bytes; removing `info/exclude` if Vibe created it and it becomes empty).
  2. If `settings_root` has a bound stealth override for `common_dir`, uses `checkout_key_from_canonical(canonical_worktree_path)` to remove `<mount>/` subdirs inside `<vibe_root>/.vibe/mirrors/<key>/` (under `.mirror.lock`, never unlinking `.mirror.lock`) and removes `<vibe_root>/vibevm/vibespecs/boot/local/STEALTH-BOOT-<key>.md` if present.
- Add `has_managed_redirects(worktree_top: &Path) -> bool`: fast read-only check whether any of the 5 managed redirect files in `worktree_top` starts with `HEADER`.

---

## 3. Requirements & Check Target Anchoring (`crates/vibe-requirements`, `crates/vibe-check`)

- `DialectSourceRead` (`crates/vibe-requirements/src/change/model/dialect.rs`) adds `pub source_root: PathBuf` and `pub anchor: SourceAnchor` (resolved from `selected.selected_root` for `Project`, `selected.bound_target` for `Target`; refusing `Target` when `bound_target` is `None`).
- `dialect_apply.rs`, `pin_dialect.rs` + `commands/change/pin.rs`, `close.rs`, and `process/candidates.rs` read/write dialect authored files (specs, pins, closure, archive) against `source_read.source_root` (while native VibeSDD changes remain strictly on `selected.selected_root`!).
- Harden `dialect_apply.rs` archive directory creation & rename using SafeFS no-follow parent verification before creating `changes/archive` and renaming the change directory.
- `historical_dialect.rs`: when `row.anchor() == SourceAnchor::Target`, historical target Git commits intentionally omit `vibe.toml`; return an explicit unavailable/unsupported historical-base reason instead of crashing with missing manifest or fabricating a verified base.
- `vibe-check/src/checks/lowered_mirror.rs`: accept `bound_target: Option<&Path>` so `SourceAnchor::Target` checks `<bound_target>/<dir>` against `<node_root>/.vibe/mirrors/<checkout_key>/<mount>`.

---

## 4. CLI `vibe init`, SDD Commands & Worktree Synergy (`crates/vibe-cli`)

### 4.1 `vibe init` 4 Processes & Isolated/Overlay Stealth (`SDW-03`)
- CLI flags on `InitArgs`:
  - `--process-mode <vibesdd|classic|openspec|speckit>` (compatible with existing `--dialect <openspec|speckit>`; contradictory combination refuses before writes).
  - `--stealth-specs <isolated|overlay>` (valid only on Stealth + OpenSpec/SpecKit; refused on Normal, VibeSDD, or Classic).
- **Unify control flow:** remove the early `if let Some(dialect)` return in `init/mod.rs` that bypassed stealth; run placement resolution → process/dialect resolution → preflight → write → stealth binding publication!
- **Brownfield Overlay Adoption (`init/dialect.rs`):** when `anchor == SourceAnchor::Target`, if `<target_root>/openspec/config.yaml` or `<target_root>/.specify/memory/constitution.md` ALREADY exists as a regular file, **preserve its existing team contents verbatim** (report `Kept` / `existing team dialect seed`, NEVER fail with `"conflicting seed"`!) and ensure missing directories only if needed (or leave clean if already present!).
- **Interactive Wizard Order (with complete bilingual EN/RU `[F1]` help on every prompt):**
  1. Storage Mode: `Normal (in-repo)` vs `Stealth (out-of-tree)`
  2. If Stealth: CWD Role (smart default: Source repo if in Git, else Vibe dir) → Source Dir → Managed Slot vs Custom Vibe Dir (`location.toml`) → Alias
  3. **Process Mode** (4 options, `VibeSDD` default):
     - `VibeSDD` (default — native VibeVM SDD)
     - `VibeVM Classic` (classic VibeVM without SDD framework)
     - `OpenSpec + VibeVM Extensions`
     - `SpecKit + VibeVM Extensions`
  4. If Stealth + (`OpenSpec` or `SpecKit`): **Spec Placement** (smart default: `Overlay Stealth` if `<source_dir>/openspec` or `<source_dir>/.specify` exists, else `Isolated Stealth`):
     - `Isolated Stealth` / `Полный стелс` (specs in `<vibe_dir>`, 0 dialect files in `<source_dir>`)
     - `Overlay Stealth` / `Стелс-надстройка` (team specs stay in `<source_dir>`, VibeVM + per-worktree mirrors in `<vibe_dir>`)
  5. Metadata (`Group`, `Name`, `Role` for Normal, `Version`, `Author`, `License`, `Description`, 3 formats, `Commit vibedeps/ in Git?` for Normal/external Vibe dir, and `materialize-local` for Stealth).
- Shared CLI resolver `crates/vibe-cli/src/commands/stealth_select.rs`:
  - Reusable `#[derive(Args)] pub struct TargetPairArgs { #[arg(long = "vibe-dir")] pub vibe_dir: Option<PathBuf>, #[arg(long = "source-dir")] pub source_dir: Option<PathBuf> }` flattened onto `vibe check`, `vibe change *`, `vibe dialect check`, `vibe install`, `vibe coverage`, `vibe where`, `vibe spec new|fmt`!
  - Preserves `--global` isolation on `vibe check` (refusing `--source-dir`/`--vibe-dir` with `--global`).

### 4.2 Worktree Synergy, Per-Worktree `STEALTH-BOOT`, Preview Fix, Cleanup & TUI (`SDW-04`)
- **Per-worktree atomic `STEALTH-BOOT-<checkout-key>.md`** (`stealth_boot.rs`):
  - Writes to `<source_root>/vibevm/vibespecs/boot/local/STEALTH-BOOT-<checkout-key>.md` via temp-file + atomic rename (inside `boot/local/` with `.gitignore = *\n`).
  - Passes BOTH `source_root` and `target_dir` into `render_stealth_redirect(source_root, Some(target_dir))` so concurrent `wt-a` and `wt-b` launches get exact branch-specific target instructions and NEVER clobber each other!
- **Fix M4 (`+child --dry-run` preview bug):**
  - In `wt/agent.rs` + `preview.rs`, pass `donor` separately from `source_root` to `Preview` (`parent_snapshot` ALWAYS inspects `donor`, NEVER `source_root`!), and resolve implicit stealth binding for pending `+child` / `+wt` dry-runs!
- **Fix M1 (`materialize-local` propagation on child/new worktree creation):**
  - In `wt/hydrate.rs`, when destination has no `vibe.toml`, check if `dst` is stealth-bound AND `src` has Vibe-managed redirects (`stealth::has_managed_redirects(src)`): if so, run `stealth::materialize(&repo, &vibe_root, false)` for `dst` (respecting `protected` dirty paths and tracked files, adding `dst`'s own `# worktree <hash>` section in `info/exclude`)!
- **Fix M2 (Cleanup on `vibe wt remove` / `prune` / `+remove`):**
  - In `wt/mod.rs` (post-remove / post-prune) and `agent/launch/worktree_exit.rs` (post `+remove`), call `stealth::cleanup_worktree_stealth_artifacts(settings.as_deref(), &common_dir, &removed_path)` (best-effort, non-fatal if no stealth binding).
- **Fix M3 (Files & Worktrees TUI read-only stealth detection):**
  - In `workspace_tui/dir_prober/phase_a.rs`, when a Git worktree has no local `vibe.toml`, perform a bounded read-only stealth lookup (`resolve_stealth_override_for_path`) to display its stealth project coordinate (`vibe_coord`) without ever creating or mutating settings!

---

## 5. Non-Negotiable Quality Gates
- Every modified/added `.rs` file strictly `< 600` physical lines (`wc -l < 600`).
- Zero `unsafe`, zero `.unwrap()`/`.expect()` in domain paths (`conform` 0 new), zero stale `fs-guard` entries, zero AI attribution in commits/code/comments.
- `rustfmt --edition 2024`, `cargo test`, `cargo xtask specmap` (0 suspects, 0 orphans), `vibe check` (0 errors), Windows GNU cross-check.
- **Mode 3 Live Cold-Subagent Matrix (S1–S6):** all 6 blind subagent scenarios MUST pass with 100% canary reproduction before closeout!
