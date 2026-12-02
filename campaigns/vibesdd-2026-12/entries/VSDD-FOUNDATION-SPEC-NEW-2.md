# VSDD-FOUNDATION-SPEC-NEW-2

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The spec new XML command exclusively publishes canonical title-only or single-section documents and emits one success or refusal report.

**Write.** `crates/vibe-cli/src/cli/spec.rs`, `crates/vibe-cli/src/cli.rs`, `crates/vibe-cli/src/cli/command.rs`, `crates/vibe-cli/src/commands/spec/mod.rs`, `crates/vibe-cli/src/commands/spec/new.rs`, `crates/vibe-cli/src/command_progress.rs`, `crates/vibe-cli/src/command_progress/inventory.rs`, `crates/vibe-cli/src/main.rs`, `crates/vibe-cli/src/composition.rs`, `crates/vibe-cli/tests/foundation_spec_new.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test foundation_spec_new foundation_new_xml && bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe foundation_new_transaction && bash tools/cargo-test-ran.sh -p vibe-safefs --lib foundation_staged_publication`

**Depends on.** `VSDD-FOUNDATION-SPEC-NEW-1`, `VSDD-FOUNDATION-PREP-2`, `VSDD-FOUNDATION-SPEC-FMT-3`

**Read first.**
- `crates/vibe-cli/src/commands/spec/target.rs`: admit and SpecTarget from prerequisite.
- `crates/vibe-cli/src/cli/command.rs`: Specmap and adjacent registrations.
- `crates/vibe-cli/src/main.rs`: Change routing and code propagation.
- `crates/vibe-cli/src/composition.rs`: needs_global_registry.
- `crates/vibe-specdoc/src/doc.rs`: Title, SpecDoc, Section.
- `crates/vibe-safefs/src/file/create_new.rs`: publish_new_in can fail after linking without a receipt; use file/staged.rs::PreparedFile from FMT-3 instead. Read file/owned.rs, proof.rs::Pinned::proof and remove_dir_proved_in, and transaction/operations.rs::remove_child_expected.
- `crates/vibe-safefs/src/project/pinned.rs`: ensure_child_recording.
- `crates/vibe-cli/src/cli/units.rs`: kind parser.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-NEW-COMMAND`, `spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-NEW-CREATE-ONLY`. No status change.

**Decisions already made.**
- Serialize the ordered serde struct directly (serde_json::to_string_pretty and one stdout write). Context::emit_json stamps extra envelope keys and is not suitable for this closed wire report.
- New typed SpecArgs/SpecSubcommand::New(SpecNewArgs), positional relative_path: String, required --title, optional --format, --kind, --id and --path default dot. Keep global --json. Validate semantic choices in handler so invalid path/format/id/kind yield Error unsupported-construct and exit 1 with fix, not a clap exit or JSON plus stderr. Allowed kinds req, principle, design, prop, guide. No scenario or kind without id. --id ASCII letter followed by zero or more ASCII letters, digits, hyphens, underscores; reserve root.
- Baseline file lines (0 = new): crates/vibe-cli/src/cli/spec.rs (0), crates/vibe-cli/src/cli.rs (436), crates/vibe-cli/src/cli/command.rs (414), crates/vibe-cli/src/commands/spec/mod.rs (0), crates/vibe-cli/src/commands/spec/new.rs (0), crates/vibe-cli/src/command_progress.rs (600), crates/vibe-cli/src/command_progress/inventory.rs (0), crates/vibe-cli/src/main.rs (542), crates/vibe-cli/src/composition.rs (450), crates/vibe-cli/tests/foundation_spec_new.rs (0). Keep src files under 600 lines; maximum 500 changed lines. No production unwrap/expect in gated crates; start each new Rust module with specmark::scope! at the first fact above, annotate public functions with #[spec(implements = URI)] and tests with verifies. Compiled doctests for public lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Wire Spec in command enum and reexports, mod spec, progress FiniteFallback("Command spec"), inventory entry spec before specmap, main dispatch honoring Result<Option<u8>>; explicitly classify spec as not needing registry in composition. Commands::spec::run dispatches new::run. Do not add a second json flag.
2. Before creating directories validate admission, title/body model and extension agreement. Set title=Some(Title{text:title.clone(),id:Some("root".into())}), no preamble/status. Optional section uses id and title, parsed kind, no remaining metadata or children (label Default::default()). Serialize with to_xml(&doc) and reparse, check equal. Intermediate .md reports unsupported-construct until next entry. After full preflight acquire Project::lock on a portable name derived from SHA-256 of the full canonical address (stable project-local coordination under .vibe, outside the specs tree; never unlink this rendezvous). Recheck held ancestry, policy, canonical inventory and physical destination under that lock; keep it through commit and cleanup. For each ensure_child_recording result marked created capture its proof/expected state and parent immediately. Publish via prepare_in/commit_new at the held leaf; classify pre-link failures separately from post-link receipts. On late errors undo only proved creations, directories deepest first while still empty; release child handles before Windows directory removal. A proof recheck is bounded, not an atomic POSIX unlink: if guarded removal is unsupported, identity changed, or ownership cannot be proved, do not delete; report exact residual paths (including any stage) in the refusal diagnostic. No success on partial publication.
3. Declare serde report SpecNewReport fields in order protocol, state, path: Option<String>, address: Option<String>, diagnostics: Vec<Diagnostic>; path normalized when valid, otherwise null; address null on refusal; sorted diagnostic envelopes. Text: address newline to stdout on success, message and fix to stderr on refusal. JSON: one document, no extra text; exit 0/1. Error collisions target-exists, other semantic errors unsupported-construct. Use message "cannot create {path}: {reason}" and fix "use an unoccupied editable native spec path".
4. Test foundation_new_xml in UserScratch with a fresh project manifest group=local.demo, name=demo, version=1.0.0. Run argv below, assert parsed JSON exactly as shown, compare persisted bytes to to_xml(from_xml(expected)), repeated call and logical alias fail leaving snapshot identical. In binary tests foundation_new_transaction use barriers around lock acquisition and the final admission to overlap two independent callers for common/PROP-017-a.xml and common/PROP-017-b.xml; exactly one succeeds, loser gets target-exists, only winner is in the inventory. Use a private CLI publish seam returning the real commit receipt then an injected downstream error, also swapping in a same-byte foreign inode. The safefs libtest exercises the earlier post-link/pre-stage-cleanup error, where the stage still exists. For both windows: supported native rollback touches only owned entries; unsupported POSIX late cleanup reports the remaining paths and preserves the foreign file. Check title-only, mismatched --format md, traversal, reserved root and invalid --kind with and without --json.
```text
spec new domain/payments.xml --title Payments --id PAY --kind req --json
{"protocol":"vibe-spec-new/1","state":"created","path":"domain/payments.xml","address":"spec://local.demo/demo/domain/payments","diagnostics":[]}
<spec xmlns="https://vibevm.org/spec/1"><title id="root">Payments</title><section id="PAY" title="Payments" kind="req"></section></spec>
```

**Not in this entry.** Markdown emission, noncooperating-writer atomic guarantees, or modifying an existing document.

Entries that write `crates/vibe-cli/src/cli/spec.rs`, `crates/vibe-cli/src/cli.rs`, `crates/vibe-cli/src/cli/command.rs`, `crates/vibe-cli/src/commands/spec/mod.rs`, `crates/vibe-cli/src/commands/spec/new.rs`, `crates/vibe-cli/src/command_progress.rs`, `crates/vibe-cli/src/command_progress/inventory.rs`, `crates/vibe-cli/src/main.rs`, `crates/vibe-cli/src/composition.rs`, `crates/vibe-cli/tests/foundation_spec_new.rs` run one after another.
