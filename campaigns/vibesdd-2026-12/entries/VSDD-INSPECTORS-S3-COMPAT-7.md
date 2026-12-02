# VSDD-INSPECTORS-S3-COMPAT-7

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Directory-layout publishing compares the target registry’s previous package before writing the candidate.

**Write.** `crates/vibe-publish/src/layout_publish.rs`, `crates/vibe-publish/src/compat/layout_baseline.rs`, `crates/vibe-publish/src/compat.rs`, `crates/vibe-publish/tests/compat_publish_layout.rs`, `crates/vibe-publish/src/layout_publish/monorepo.rs`, `crates/vibe-publish/src/layout_publish/localdir.rs`, `crates/vibe-publish/src/layout_publish/working_copy.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-publish --test compat_publish_layout layout_gate_checks_target_tree`

**Depends on.** `VSDD-INSPECTORS-S3-COMPAT-4`, `VSDD-INSPECTORS-S3-COMPAT-6`

**Read first.**
- `crates/vibe-publish/src/layout_publish.rs`: publish, read_target, publish_batch, LayoutTarget.
- `crates/vibe-publish/src/layout_publish/localdir.rs`: local staging.
- `crates/vibe-publish/src/layout_publish/monorepo.rs`: target fetch and retry.
- `crates/vibe-publish/src/compat/gate.rs`: gate.
- `crates/vibe-publish/src/compat.rs`: inventory and compare.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-PUBLISH-GATE`. Leave statuses unchanged.

**Decisions already made.**
- Preserve source compatibility of LayoutPublishConfig: add `publish_with_anchor_policy(config:&LayoutPublishConfig,cancellation:&CancellationToken,allow:bool)->Result<(LayoutPublishOutcome,Option<CompatReport>),PublishError>`. Existing single-package publish delegates false. Shared gate in compat.rs; never mistake an inaccessible mount for an empty registry.
- Baseline wc -l in Write order: 574, new, new, new, 245, 138, 86. Limit diff to 500 changed lines; every authored src file below 600. No production unwrap/expect, new files specmark::scope! at the first cited fact, public functions #[spec(implements = URI)], public lib.rs items and traits compiled doctests. cargo fmt; clippy -D warnings; lead alone regenerates specmap.json.

**Tests and steps.**
1. In single-package publisher obtain held read_target for Localdir, Monorepo or WorkingCopy. Verify accessible root; enumerate `<group>/<name>/v<version>` directories from target, never global cache. Load greatest lower version and validate identity, run gate before staged write/index refresh/commit. Pass the exact private Staged.payload used for hashing and placement to the gate; never inventory mutable config.source_dir. Gate while holding the selected target, in localdir and working_copy before their dry_run/unchanged returns, and inside every monorepo attempt immediately after fetching the target tree, before its dry_run/unchanged return or commit_batch; generic publish_batch without a single-release policy retains current behavior. On target retry re-evaluate against the actual refreshed tree before mutation; cancellation unchanged. First publication only when authoritative enumeration succeeded.
2. Return full report on refused breaking and nonblocking info or allow, no report on lookup failure. Use an isolated Localdir, a temporary working copy, and a local bare monorepo remote; no live publishing.
3. In `layout_gate_checks_target_tree` use this fixture:
~~~~text
org.acme/auth/v1.0.0/vibe.toml
org.acme/auth/v1.0.0/vibevm/vibespecs/D.xml
~~~~
Prior D.xml has Plain; 1.1.0 removes it. Refusal: no v1.1.0 and no index/journal modifications; first release against genuinely empty root succeeds in dry-run with None. Nonexistent root, mismatched selected manifest and allow=true all obey refusal rules. For all three targets a breaking dry-run and an otherwise unchanged candidate with a breaking lower baseline must refuse before placement/commit; bypassed dry-run returns the report. Force the first monorepo push to lose to a fixture writer introducing a newer lower version with a new anchor: assert the gate runs against that winner on retry, refuses and makes no second commit or push. Mutate the original after staging; check actual published D.xml and the report against the same staged inventory, also on retry. Run the named Check.

**Not in this entry.** Changing registry-wide batch mirroring semantics or adding a network client.

Entries that write `crates/vibe-publish/src/layout_publish.rs`, `crates/vibe-publish/src/compat.rs`, `crates/vibe-publish/src/layout_publish/monorepo.rs`, `crates/vibe-publish/src/layout_publish/localdir.rs`, `crates/vibe-publish/src/layout_publish/working_copy.rs` run one after another.
