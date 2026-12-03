# TRACK-U-UPGRADE-4

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Locate items by symbol rather than line number.

**Outcome.** Conversion and skill previews bind only the selected files and project projections.

**Write.** `crates/vibe-workflow/src/tracks/upgrade.rs`, `crates/vibe-cli/src/commands/workflow/upgrade.rs`, `crates/vibe-cli/src/commands/workflow/upgrade_preview.rs`, `crates/vibe-cli/tests/workflow_upgrade_preview.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test workflow_upgrade_preview upgrade_preview_binds_bytes_and_skill_projection`

**Depends on.** `TRACK-U-UPGRADE-1`

**Read first.** `vibe_specdoc::convert`, `commands/refactor/convert_source.rs`, `cli/skill.rs::SkillInstallArgs`.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE`.

**Decisions already made.**
- Integrate upgrade previews in the CLI adapter (already depends on `vibe-specdoc`); transport-neutral planner accepts projected evidence bound to original inputs and role, not guessed output from CLI stdout. Only explicit bounded no-follow regular files; never directory, empty selection or `convert-spec-src`. Production adapter holds source bytes, target sibling path and preimage/absence; reject occupied target or alias. Record removal of old path and exact proposed creation.

**Tests and steps.**
1. Run actual `vibe refactor convert-source <file> --to markdown|xml --dry-run` then `vibe_specdoc::convert` over held UTF-8 bytes with matching direction/vocabulary, reverse using opposite direction, compare parsed IR and actual round-trip bytes. Bind projected output, reverse projection, path set/preimages/class to candidate. `ByteStable` eligible; `IrStableLoss` requires explicit byte-loss consent; `IrDivergent` refuses even with --force despite dry-run success. Recheck source/sibling just before real per-file convert; verify exactly projected bytes and old path absence. Test divergent, loss without consent, stale sibling and untouched historical neighbor.
2. Preview exact projection `vibe skill install --path <consumer> --scope project --skill <selected-name> --agent <selected-agent> --dry-run`; reject empty selectors/all/user/both and outside project destinations. On reviewed authorization run identical selector with `--yes` instead of `--dry-run`, isolated settings/home; compare actual planned destination bytes to held package source and capture report, including idempotent second run. Unsupported/skipped/aborted reports are not installations: test exit zero without projection, verify no writes outside scope. Keep unchanged/skipped with matching bytes distinct from newly installed.

3. In `upgrade_preview_binds_bytes_and_skill_projection`, compare the complete URI-keyed fact inventory of the held original, forward projection, reverse projection and actual converted file for Markdown → SpecDoc5 XML → Markdown and the opposite direction. Require 100% agreement on `status`, raw canonical `requires` order, `action`, `actionstage`, `audience`, `ref` and attribute absence (notably `requires` on voids). Include live code, self-carried, external-with-ref and tombstone fixtures; use `progress-core` for status, requirements and terminal resolution. Removing, changing or reordering a field in a projection, or losing an address, refuses before conversion even with `--force` or byte-loss consent; formatting loss cannot excuse fact loss.

**Size and gates.** Baseline existing Write files: none; other paths absent. Recount prerequisite-created modules. Budget (authored lines including tests, fixtures and fold scaffold): 220 adapter + 240 tests; hard limit 500 changed authored lines and 600 physical lines per Rust file. Only machine-sealed recordings excluded. Use exact spec URI(s) above for scope and implementation edges, doctests for public lib.rs items, spec-linked errors, no domain unwrap/expect; cargo fmt, clippy -D warnings and no new conform findings. Lead owns specmap regeneration.

**Not in this entry.** No direct baseline edits, sealed-package changes, legacy eval regeneration or unrelated commands.

Entries that write crates/vibe-workflow/src/tracks/upgrade.rs run one after another.
Entries that write crates/vibe-cli/src/commands/workflow/upgrade.rs run one after another.
Entries that write crates/vibe-cli/src/commands/workflow/upgrade_preview.rs run one after another.
Entries that write crates/vibe-cli/tests/workflow_upgrade_preview.rs run one after another.
