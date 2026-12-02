# VSDD-INSPECTORS-S3-COMPAT-5

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** registry check-compat prints one completed offline comparison with exit 1 only for breaking rows or pre-report refusal.

**Write.** `crates/vibe-cli/src/cli/registry.rs`, `crates/vibe-cli/src/commands/registry/mod.rs`, `crates/vibe-cli/src/commands/registry/compat.rs`, `crates/vibe-cli/src/command_progress.rs`, `crates/vibe-cli/src/composition.rs`, `crates/vibe-cli/tests/registry_check_compat.rs`, `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`, `crates/vibe-cli/src/main.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test registry_check_compat offline_compat_exit_and_wire`

**Depends on.** `VSDD-INSPECTORS-S3-COMPAT-4`, `VSDD-FOUNDATION-PREP`

**Read first.**
- `crates/vibe-cli/src/cli/registry.rs`: RegistrySubcommand.
- `crates/vibe-cli/src/commands/registry/mod.rs`: run dispatch.
- `crates/vibe-cli/src/commands/registry/publish.rs`: RegistryLayers merge for local directories.
- `crates/vibe-cli/src/command_progress.rs`: RegistrySubcommand exhaustive match.
- `crates/vibe-cli/src/composition.rs`: needs_global_registry.
- `crates/vibe-publish/src/compat.rs`: inventory, compare, local_baseline.
- `crates/vibe-registry/src/store.rs`: store lookup only.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-COMMAND`, `spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-REPORT`. Status: `COMPAT-COMMAND`, `COMPAT-REPORT` become impl/done in this entry.

**Decisions already made.**
- RegistrySubcommand::CheckCompat(CompatArgs) with long `--against` Option<String>, `--path` PathBuf default ., global --json. No registry setup mutation or online fallback; when `--against` is a path run independently of unrelated configured registries. Completed comparison JSON is the ordered struct written with serde_json directly, without CLI envelope or value-map reordering.
- Baseline wc -l in Write order: 570, 165, new, 600, 450, new, 47, 542. Limit diff to 500 changed lines; every authored src file below 600. No production unwrap/expect, new files specmark::scope! at the first cited fact, public functions #[spec(implements = URI)], public lib.rs items and traits compiled doctests. cargo fmt; clippy -D warnings; lead alone regenerates specmap.json.

**Tests and steps.**
1. Add the variant and a compat handler returning an explicit process status for completed/refused comparisons. Add CheckCompat to the FiniteFallback registry arm and bypass global-registry provisioning for this read-only subcommand. Read effective local declaration layers as in publish, include checked-out local directories and machine store/installed slots; no resolver that writes on cache miss.
2. Give registry::run the single CheckCompat dispatch arm: return `Result<Option<u8>>` for registry dispatch, mapping all existing Result<()> branches to None. Its compat handler writes one JSON report or CompatReport::text to stdout for completed comparisons (return Some(0) or Some(1) from error count); on baseline refusal write replay-target-not-found only to stderr, no stdout, return Some(1), not Err. Adapt both main.rs callers (Command::Registry and the top-level Publish alias) to honor Some(code) directly, pass None/ordinary errors through their old finish path. Do not separately intercept CheckCompat or propagate its expected refusal into composition::finish’s JSON error renderer.
3. In `offline_compat_exit_and_wire` use this fixture:
~~~~text
registry check-compat --path candidate --against prior --json
registry check-compat --path candidate --against missing --json
~~~~
Run real UserScratch binary in temp cwd. Both manifests org.acme/auth, versions 1.1.0 and 1.0.0; prior D.xml has Plain, candidate lacks it. First exit 1, exact protocol and one removed-without-tombstone, stderr empty on the first; second exit 1, empty stdout and replay-target-not-found on stderr. Replace candidate with heirless tombstone: exit 0, stdout contains the sole JSON report (or text summary errors=0 infos=1), stderr empty. Repeat breaking/refused in text mode and assert both streams and status. Verify files unchanged. Run the named Check.
4. In PROP-089 replace only `status="spec/done"` with `status="impl/done"` on the opening tags `COMPAT-COMMAND`, `COMPAT-REPORT`.

**Not in this entry.** Publisher authentication, remote baseline acquisition or command-name changes.

Entries that write `crates/vibe-cli/src/cli/registry.rs`, `crates/vibe-cli/src/commands/registry/mod.rs`, `crates/vibe-cli/src/command_progress.rs`, `crates/vibe-cli/src/composition.rs`, `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`, `crates/vibe-cli/src/main.rs` run one after another.
