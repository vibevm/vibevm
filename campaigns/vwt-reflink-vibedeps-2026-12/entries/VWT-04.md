# Entry `VWT-04` — Per-Disk `vibedeps` CAS Store & Opt-In Trusted `symlink` Boundary

- **Milestone:** M2 (`vibedeps` CAS & Opt-In Symlink) · **Wave:** 3 · **Depends on:** `VWT-01`, `VWT-02`, `VWT-03`
- **Live `specmark` Anchor (Waves 1–5):** `spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW`
- **Owned Write Area (Verified Against `HEAD b63012295`):**
  - `crates/vibe-safefs/src/{lib.rs, trusted_boundary.rs (new)}`
  - `crates/vibe-workspace/Cargo.toml` (add `vibe-reflink` dependency)
  - `crates/vibe-workspace/src/vibedeps/{cas.rs (new), declared_read.rs}` (coordinate cleanly with existing `slot_cow.rs` without exceeding 600 LOC)
  - `crates/vibe-workspace/src/vibedeps.rs`
  - `crates/vibe-workspace/src/install/{lifecycle_apply.rs, placement.rs, prune.rs}`
  - `crates/vibe-install/src/{lib.rs, apply.rs}` (**strict-zero `fs-guard`**, keep `apply.rs` ≤ 600 LOC!)
  - `crates/vibe-cli/src/commands/clean.rs` (safe handling of whole-root & per-slot symlinked `vibedeps` — NEVER call `remove_dir_all` into shared CAS!)
  - `crates/vibe-app/{Cargo.toml, src/paths/link.rs}` (delegate Windows NTFS junction creation to `vibe_reflink::create_dir_junction` for single source of truth!)

## Exact Scope & API Contract
1. **Per-Disk Immutable `vibedeps` CAS Store (`vibe-workspace/src/vibedeps/cas.rs`):**
   - Key: `cas_key(source_hash, spec_format, converter_recipe, overlay_hash) -> String` (16 lowercase hex chars of SHA-256).
   - Store path inside a `vibe_core::storage::Library`: `<library_path>/store/vibedeps/<group>.<name>/<version>/<cas_key>/`.
   - `select_store_for_workspace(workspace_root, storage_cfg) -> SelectedStore`: checks every registered library in `storage.toml` via `vibe_reflink::same_volume(workspace_root, &lib.path)` and picks the same-volume library for zero-copy CoW reflink; falls back cleanly to `default` library when no library sits on the target disk.
   - `ensure_cas_entry(store, key, materialize_fn)`: acquires exclusive `<store_root>/.vibe-store.lock`, stages into a sibling temp dir, atomically renames into final `<cas_key>/` (safe under concurrent worktrees). Mutable `in-place` git slots NEVER enter CAS.
   - `materialize_slot_from_cas(cas_entry, slot_dest, link_mode, cache)`: links/clones/copies CAS entry into `vibevm/vibedeps/<group>.<name>/<version>/` using `vibe-reflink::link_tree` (5 modes: `auto`, `reflink`, `hardlink`, `copy`, `symlink`).
2. **Explicit Opt-In `symlink` Mode for `vibevm/vibedeps/` (Owner A1):**
   - **Default stays 100% strict `no-follow`** (`PROP-056` / `PROP-072`)!
   - When `LinkMode::Symlink` is explicitly configured:
     1. Per-slot directory symlink/junction `vibevm/vibedeps/<group>.<name>/<version> -> <trusted_store>/.../<cas_key>/`. `prune.rs` and `clean.rs` detect symlink/junction slots and ONLY unlink the link (never deleting into the shared CAS store!).
     2. Whole-root symlinked `vibevm/vibedeps`: detected cleanly via `symlink_metadata()` (Unix symlink or Windows reparse point); `prune.rs` becomes a safe no-op and `clean.rs` unlinks ONLY the root symlink (replacing raw `remove_dir_all` at `clean.rs:146`!).
   - **`vibe-safefs::TrustedVibedepsPolicy` (`trusted_boundary.rs`):**
     - Off by default (`TrustedVibedepsPolicy::strict()`).
     - Opt-in `TrustedVibedepsPolicy::with_trusted_roots(Vec<PathBuf>)`: allows crossing **at most the single configured `vibedeps` or slot boundary symlink/junction** ONLY when its canonical target lies strictly inside one of `trusted_roots` (configured `storage.toml` library store roots or explicitly configured `linking.vibedeps_target`). Every subdirectory and file read *inside* the slot still enforces strict `open_dir_nofollow` / `open_file_nofollow`! Untrusted or unconfigured symlinks are hard-refused.
3. **Discipline:** `vibe-safefs` & `vibe-app` are `gated_pub_doctest` — every new `pub` item has a compiled rustdoc example; `vibe-install` keeps 0 raw `std::fs` calls; every file ≤ 600 LOC.

## Verification (Fail-Before / Pass-After)
- `rustfmt --edition 2024 --check` on all touched files
- `bash tools/cargo-test-ran.sh -p vibe-safefs -p vibe-workspace -p vibe-install -p vibe-app -p vibe-cli` (including multi-disk `storage.toml` same-volume selection test across `/data` vs `/fast`, concurrent CAS lock test, opt-in `symlink` per-slot + whole-root `prune` & `clean` safety test, and untrusted-symlink hard-refusal test!)
- `cargo xtask specmap && cargo xtask specmap --check && cargo xtask fs-guard check && cargo xtask conform check` (0 new findings)
