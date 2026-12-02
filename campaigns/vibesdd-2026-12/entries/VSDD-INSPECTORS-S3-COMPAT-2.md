# VSDD-INSPECTORS-S3-COMPAT-2

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Public inventory includes published lowered baseline sections without importing closed or change-space documents.

**Write.** `crates/vibe-publish/src/compat.rs`, `crates/vibe-publish/src/compat/inventory.rs`, `crates/vibe-publish/src/compat/lowered.rs`, `crates/vibe-publish/tests/compat_lowered.rs`, `crates/vibe-publish/Cargo.toml`, `Cargo.lock`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-publish --test compat_lowered lowered_baseline_only`

**Depends on.** `VSDD-INSPECTORS-S3-COMPAT-1`

**Read first.**
- `crates/vibe-facts/src/scan/dialect.rs`: capture_dialect_tree and with_dialect_sources.
- `crates/vibe-dialect/src/recipe.rs`: LoweredDocument.space/path/doc.
- `crates/vibe-dialect/src/manifest.rs`: LoweredManifest document membership.
- `crates/vibe-workspace/src/vibedeps/derived/dialect.rs`: published mount tree and manifest.
- `crates/vibe-publish/src/compat/inventory.rs`: insert_document.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-CLASSIFICATIONS`. Leave statuses unchanged.

**Decisions already made.**
- Standalone comparison must not run lowering recipes. Read the release’s own published lowered spec documents and their LOWERED.toml inventory, not arbitrary source files or a live build. A declared mount with unavailable expected baseline bytes is an unreadable release, not evidence of deletion.
- Baseline wc -l in Write order: new, new, new, new, 42, 8596. Limit diff to 500 changed lines; every authored src file below 600. No production unwrap/expect, new files specmark::scope! at the first cited fact, public functions #[spec(implements = URI)], public lib.rs items and traits compiled doctests. cargo fmt; clippy -D warnings; lead alone regenerates specmap.json.

**Tests and steps.**
1. Add vibe-dialect.workspace = true unless that exact line is already there. Use manifest dialect_rows to enumerate admitted mounts and read the materialized LOWERED.toml, include documents whose declared space is baseline and parse their actual published bytes. Skip native traversal of the same mount to avoid duplicates; use insert_document for every read, so plain sections/tombstones survive. Refuse missing, inconsistent, escaping or duplicate paths; never invoke recipe.lower, install or network.
2. In `lowered_baseline_only` use this fixture:
~~~~text
<spec xmlns="https://vibevm.org/spec/1"><title id="root">Session</title><Idle title="Idle" kind="req"/><Gone title="Gone"><status stage="spec" state="void"/></Gone></spec>
~~~~
Build a declared openspec mount in fixture using the existing lowered manifest writer with baseline session, change/closed copies. Published bytes above give spec://org.acme/auth/openspec/session#Idle and #Gone only; keep Gone→Void(None). Change raw upstream prose after writing mount; inventory is unchanged, and no files are generated. Run the named Check.

**Not in this entry.** Re-running dialect lowering in the inspector or using a kind-only index.

Entries that write `crates/vibe-publish/Cargo.toml`, `Cargo.lock`, `crates/vibe-publish/src/compat.rs`, `crates/vibe-publish/src/compat/inventory.rs` run one after another.
