# VSDD-FOUNDATION-SPEC-FMT-2

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Spec fmt --check reports a deterministic XML batch difference or refusal without publishing any bytes.

**Write.** `crates/vibe-cli/src/cli/spec.rs`, `crates/vibe-cli/src/commands/spec/mod.rs`, `crates/vibe-cli/src/commands/spec/fmt.rs`, `crates/vibe-cli/src/commands/spec/fmt/preflight.rs`, `crates/vibe-cli/tests/foundation_spec_fmt.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test foundation_spec_fmt foundation_fmt_check_xml`

**Depends on.** `VSDD-FOUNDATION-SPEC-NEW-2`, `VSDD-FOUNDATION-SPEC-FMT-1`

**Read first.**
- `crates/vibe-cli/src/cli/spec.rs`: SpecSubcommand.
- `crates/vibe-cli/src/commands/spec/target.rs`: admit.
- `crates/vibe-specdoc/src/xml_annotations/format_loss.rs`: xml_format_observation.
- `crates/vibe-safefs/src/file/source_read.rs`: SourceObservation.identity.
- `crates/vibe-safefs/src/file/project_methods.rs`: preflight_set.
- `crates/vibe-dialect/src/diagnostic.rs`: sort_diagnostics.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-CHECK`, `spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-COMMENT-LOSS`. No status change.

**Decisions already made.**
- Serialize the ordered serde struct directly (serde_json::to_string_pretty and one stdout write). Context::emit_json stamps extra envelope keys and is not suitable for this closed wire report.
- SpecFmtArgs { check: bool, allow_comment_loss: bool, path: PathBuf, paths: Vec<String> }; --path defaults dot; require at least one path. SpecFmtReport in declaration order protocol, mode, state, files, diagnostics. File row path, canonical: Option<bool>, written: bool, comments: Vec<CommentLocation>; CommentLocation { file: String, line: usize }. Exit 1 for refused/different, else 0. No extra stdout/stderr with --json.
- Baseline file lines (0 = new): crates/vibe-cli/src/cli/spec.rs (0), crates/vibe-cli/src/commands/spec/mod.rs (0), crates/vibe-cli/src/commands/spec/fmt.rs (0), crates/vibe-cli/src/commands/spec/fmt/preflight.rs (0), crates/vibe-cli/tests/foundation_spec_fmt.rs (0). Keep src files under 600 lines; maximum 500 changed lines. No production unwrap/expect in gated crates; start each new Rust module with specmark::scope! at the first fact above, annotate public functions with #[spec(implements = URI)] and tests with verifies. Compiled doctests for public lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Add nested Fmt variant, call fmt::run(ctx:&Context,args:SpecFmtArgs) -> anyhow::Result<Option<u8>>. Reuse shared held admission for every argument; keep held dirs and byte observations. Check duplicate normalized portable identity, hardlink aliases by file identity, ancestor conflicts before processing contents. Invalid/missing paths get unsupported-construct; entries in files only for admitted paths, one per normalized path, canonical null if unevaluated. Gather diagnostics and sort with sort_diagnostics. Process in normalized path byte order, not argv order.
2. Use xml_format_observation on retained UTF-8. Preserve input and canonical output plus occurrence rows. Refusal message "cannot format {path}: {reason}"; fix "supply a regular editable native spec file". Comment loss alone never refuses check; text differences one line per changed path then indented file:line entries, refusals and fixes on stderr. Intermediate write invocation must refuse without writing until publication lands. No diagnostic for a plain difference.
3. Add foundation_fmt_check_xml using UserScratch. Run --json spec fmt --check b.xml a.xml in legacy local.demo/demo. Use title-only canonical a.xml made with spec new; b.xml literal below. Assert bytes untouched, protocol vibe-spec-fmt/1, mode check, state different, files a.xml (true,false,[]) then b.xml (false,false,two line 2 locations), diagnostics []. Run only a.xml -> ok, code 0; bad path + b.xml -> refused, no written rows. Repeat duplicate, alias, symlink, generated boot, excluded sources and parse errors; text streams never call a difference an error.
```text
<spec xmlns="https://vibevm.org/spec/1">
<!--one--><!--one--><title id="root">B</title>
</spec>
```

**Not in this entry.** Write mode transaction or Markdown.

Entries that write `crates/vibe-cli/src/cli/spec.rs`, `crates/vibe-cli/src/commands/spec/mod.rs`, `crates/vibe-cli/src/commands/spec/fmt.rs`, `crates/vibe-cli/src/commands/spec/fmt/preflight.rs`, `crates/vibe-cli/tests/foundation_spec_fmt.rs` run one after another.
