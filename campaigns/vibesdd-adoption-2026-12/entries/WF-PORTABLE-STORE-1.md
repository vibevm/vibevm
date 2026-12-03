# WF-PORTABLE-STORE-1

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Every outgoing bundle is checked against its actual destination and bytes before any publishable write.

**Write.** `crates/vibe-workflow/src/lib.rs`, `crates/vibe-workflow/src/portable.rs`, `crates/vibe-workflow/tests/publishability_checks_every_write.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workflow --test publishability_checks_every_write publishability_checks_every_write -- --exact`

**Depends on.** WF-CORE-MODEL-2

**Read first.** `crates/vibe-safefs/src/lib.rs` (Project, Pinned, path_identity_key), `crates/vibe-safefs/src/component.rs` (split_relative), `crates/vibe-safefs/src/project.rs` (Project::dir), `crates/vibe-safefs/src/file/bounded.rs` (held reads), `vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml` (WF-PORTABLE-STATE).

**Spec.** <spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE>.

**Decisions already made.**
- Target ≤500 changed authored lines; maximum 600 lines per Rust file. Use `specmark::scope!` and `#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE")]` with the exact Spec URI, doctests on public items in `src/lib.rs`, no `.unwrap()` or `.expect()` in domain code, `cargo fmt`, clippy `-D warnings`, zero new conform findings. Lead regenerates `specmap.json`. All workflow Rust paths in Write were absent (0 lines) at the planned commit.
- Export `pub mod portable;`. `Bundle = BTreeMap<String,Vec<u8>>`; `preflight(project, held_existing_parent, missing_suffix, storage_kind, local_grant, bundle) -> Result<CheckedWrite,WorkflowRefusal>` opens existing components with `dir_if_present` only; no create even on initial shared start. Private fields bind held parent identity, validated suffix, derived exposure, exact sorted file digests and owned bytes; no caller-supplied publishable bit. The only install path consumes this nonserializable capability after rechecking held identity, exposure and exact bytes; no write on failure. Public destination means shared or Git-exposed custom; private is allowed only when untracked and ignored in Git, or local outside Git. Explicit custom path requires a held local grant (never infer it from imported state). Fail closed on indeterminate Git evidence.
- Private `.vibe/workflows/<id>/`, shared `vibevm/workflows/<id>/`. Refuse any alias into `vibevm/vibespecs/`, materialized or configured spec roots. Git exposure is from the actual containing worktree: use literal pathspecs with `git --literal-pathspecs ls-files -z -- <relative>`, and literal NUL-delimited input to `git check-ignore --stdin -z`. Check each outgoing leaf: shared requires an actual containing worktree; indexed files remain shareable even under an ignore rule, but any ignored unindexed destination/leaf refuses `WF-UNSAFE-PATH` (including a partly indexed subtree). Never equate unignored with already committed; inside a worktree an unignored custom root is publishable even with an empty index. Outside a worktree require explicit private grant. Do not write to the index. Use held-parent traversal even for a missing leaf; disallow symlinks/reparse points, aliasing component identity keys, absolute/UNC/drive prefixes, backslashes, `..`, and identity changes before publication. No path-string check followed by ambient opens.
- Portable bytes are UTF-8 declared assets only: generation metadata, candidate inventory, effect/receipt and relative evidence. Reject opaque/unlisted bytes rather than guessing their exposure. On any outgoing publishable byte stream reject private markers `VIBE_PRIVATE`, PEM private key headers, credential assignments (`password`, `token`, `api_key`, `secret` followed by `=` or `:` and a nonempty value, case-insensitive including JSON quoting), and bearer authorization headers. Apply recursively to referenced text, not just filenames; do not promise detection of arbitrary secrets. Reject unexportable fields rather than redacting signed bytes.

**Tests and steps.**
1. Implement held destination classification and the preflight function once; return `WF-UNSAFE-PATH` for unsafe/unconfirmed roots, `WF-SECRET-DETECTED` for nonpublishable bytes. Keep destination Git exposure in the checked snapshot; recompute at write time.
2. In `publishability_checks_every_write`, create an offline temp Git consumer with ignored `.vibe/`, unignored `vibevm/workflows/` and an explicitly indexed `elsewhere/book.txt`. Exercise private, shared, tracked custom, unignored custom, forced-tracked private, ungranted custom and spec-root alias. Seed source/evidence bytes exactly:
```text
src/check.rs
evidence/result.txt
VIBE_PRIVATE never-export
```
3. Assert clean generation passes, then pass the same placement with late evidence containing the marker: refuse it. Repeat with marker in a receipt, `../leak`, case alias `Evidence/result.txt` with `evidence/result.txt`, and an OS symlink/reparse fixture. Check destination bytes and index before/after, including outside sentinel. Exercise ignored shared parent, ignored unindexed child alongside an indexed sibling, indexed-but-ignored file and pathspec metacharacters. The helper leaves even the missing shared leaf absent. STORE-3 proves consuming this capability on real shared start and tracked-custom writes; STORE-5 proves it again after move. No cached safe flag.

**Not in this entry.** Advancing a cursor, publishing a generation or moving a session.

Entries that write crates/vibe-workflow/src/lib.rs run one after another. Entries that write crates/vibe-workflow/src/portable.rs run one after another.
