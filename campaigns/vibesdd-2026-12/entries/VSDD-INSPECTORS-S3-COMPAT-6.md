# VSDD-INSPECTORS-S3-COMPAT-6

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** A Git publisher compares the actual previous tag before any repository creation or release push.

**Write.** `crates/vibe-publish/src/compat.rs`, `crates/vibe-publish/src/compat/gate.rs`, `crates/vibe-publish/src/compat/git_baseline.rs`, `crates/vibe-publish/src/orchestrator.rs`, `crates/vibe-publish/src/lib.rs`, `crates/vibe-publish/tests/compat_publish_git.rs`, `crates/vibe-publish/src/git_publish.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-publish --test compat_publish_git gate_before_git_effects`

**Depends on.** `VSDD-INSPECTORS-S3-COMPAT-3`

**Read first.**
- `crates/vibe-publish/src/orchestrator.rs`: Publisher::publish_inner, direct_repo_url short circuit and repo_exists_controlled.
- `crates/vibe-publish/src/creator.rs`: RepoCreator::validate_scope and push_url.
- `crates/vibe-publish/src/git_publish.rs`: private process module; existing uncontrolled ls_remote_tags drops object identity.
- `crates/vibe-publish/src/git_publish/process.rs`: run_remote_controlled, run_git_controlled and redaction.
- `crates/vibe-publish/src/lib.rs`: PublishError.
- `crates/vibe-publish/src/compat.rs`: compare, inventory and errors.
- `crates/vibe-publish/tests/cancel_effects.rs`: fake creator and cancellation.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-PUBLISH-GATE`. Leave statuses unchanged.

**Decisions already made.**
- `pub fn gate(candidate:&Release,baseline:Option<&Release>,allow:bool)->Result<Option<CompatReport>,PublishError>`: None means a SUCCESSFUL inventory established no prior, never an I/O failure. Add `PublishError::AnchorBreaking(Box<CompatReport>)` and `AnchorBaselineUnavailable`; Display includes the fact URI and fix, latter stable code replay-target-not-found. Keep original PublishConfig/PublishOutcome literals source-compatible: add `Publisher::publish_with_anchor_policy(&self,config:&PublishConfig,cancellation:&CancellationToken,allow:bool)` returning `(PublishOutcome,Option<CompatReport>)`, passing an allow bool; old methods delegate with false and discard only optional successful report. Library caller cannot waive failed lookup.
- Baseline wc -l in Write order: new, new, new, 395, 578, new, 567. Limit diff to 500 changed lines; every authored src file below 600. No production unwrap/expect, new files specmark::scope! at the first cited fact, public functions #[spec(implements = URI)], public lib.rs items and traits compiled doctests. cargo fmt; clippy -D warnings; lead alone regenerates specmap.json.

**Tests and steps.**
1. In git_baseline.rs derive greatest lower tag by stripping config.tag_prefix then semver parsing; fetch only selected tag to private TempDir, verify manifest coordinate/version, inventory release. Expose a narrow crate-private baseline list/fetch API through git_publish.rs backed by its private process::run_remote_controlled and run_git_controlled. Carry the caller’s CancellationToken into each live subprocess. Retain the advertised tag ref and object ID (peel annotated tags to commits only after validating the exact tag object); fetch to a private ref and verify it matches that ID, refusing moved/disappeared tags rather than inspecting a different release. Keep credential redaction and no caller worktree mutation. Never use checkout HEAD as a stand-in. Map failures, incomplete snapshots, or disappeared tags to AnchorBaselineUnavailable, not None.
2. In orchestrator.rs, direct mode probes exact direct URL before inspection/push; hosted mode validates scope then repo_exists, before create_repo. Known absent repo or successful tag listing with no lower release is first publication. Known present resolves baseline from authenticated URL. Freeze the candidate in a private owned release payload before lookup/remote mutation, preserving existing payload exclusions, submodule provenance and cancellation semantics. Read manifest, tag identity and inventory from that snapshot; use only the same payload plus its captured provenance for the controlled release push. Never recopy mutable config.source_dir after approval. Use gate before side effects, for dry-run too. Carry completed report in error on refusal and in detailed success return on bypass/info.
3. In `gate_before_git_effects` use this fixture:
~~~~text
v0.9.0
v0.10.0
v1.0.0
~~~~
Build a temporary bare Git repo with local tags as prior versions and candidate 1.0.0. Remove plain Old; verify candidate ref unchanged on error with completed report, bypass yields that report; inaccessible URL with bypass still fails without report. Empty successful repo/lower-version set yields None, not empty report. Change the original after staging/approval via a deterministic test seam: inspect the pushed tag’s D.xml and prove it matches the approved snapshot, not the modified source. Move the selected tag between list and fetch: refuse without mutation. Cancel a blocked local fake Git child mid-fetch, verify termination and no creation/push; assert secrets absent from diagnostics. Separate hosted fake records zero mutator calls before refusal. Run the named Check.

**Not in this entry.** Publishing any real package or changing public registry access policy.

Entries that write `crates/vibe-publish/src/compat.rs`, `crates/vibe-publish/src/orchestrator.rs`, `crates/vibe-publish/src/lib.rs`, `crates/vibe-publish/src/git_publish.rs` run one after another.
