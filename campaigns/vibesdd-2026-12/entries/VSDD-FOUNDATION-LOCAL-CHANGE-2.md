# VSDD-FOUNDATION-LOCAL-CHANGE-2

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Change new authors a local change or groups repeated installed fact citations into one validated scaffold.

**Write.** `crates/vibe-cli/src/cli/change.rs`, `crates/vibe-cli/src/cli/change/write.rs`, `crates/vibe-cli/src/commands/change/new.rs`, `crates/vibe-cli/tests/cli_change_new.rs`, `vibevm/vibespecs/common/PROP-071-change-bindings-and-closure.xml`, `crates/vibe-cli/src/commands/change/home.rs`, `crates/vibe-requirements/src/change/capture.rs`, `crates/vibe-cli/tests/change_support/mod.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_change_new foundation_local_scaffold`

**Depends on.** `VSDD-FOUNDATION-LOCAL-CHANGE-1`

**Read first.**
- `crates/vibe-cli/src/cli/change/write.rs`: ChangeNewArgs.
- `crates/vibe-cli/src/commands/change/new.rs`: generated_id, title_slug, manifest_text, run.
- `crates/vibe-requirements/src/change/capture.rs`: OriginCapture and capture_origin.
- `crates/vibe-cli/tests/change_support/mod.rs`: ChangeWorld::installed, ADDRESS, snapshot.
- `crates/vibe-cli/tests/cli_change_new.rs`: one-origin byte and JSON expectations.
- `crates/vibe-core/src/manifest/change/validation.rs`: origin citations.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-SCAFFOLD`, `spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-LOCAL-ORIGINS`. Status: `PROP-071#CHANGE-SCAFFOLD` becomes impl/done in this entry.

**Decisions already made.**
- Change from: String to Vec<String>; one complete spec address per flag, zero accepted. Keep local schema=1 and root origins = [] before [change], with comment "# Local changes require vibe >= 1.0.14.". Publish only intent.md, acceptance.md, change.toml. No project manifest edit. Preserve exact existing acceptance and one-origin intent bytes and JSON shape.
- Baseline file lines (0 = new): crates/vibe-cli/src/cli/change.rs (58), crates/vibe-cli/src/cli/change/write.rs (110), crates/vibe-cli/src/commands/change/new.rs (142), crates/vibe-cli/tests/cli_change_new.rs (95), crates/vibe-cli/src/commands/change/home.rs (28), crates/vibe-requirements/src/change/capture.rs (128), crates/vibe-cli/tests/change_support/mod.rs (146). Keep src files under 600 lines; maximum 500 changed lines. No production unwrap/expect in gated crates; start each new Rust module with specmark::scope! at the first fact above, annotate public functions with #[spec(implements = URI)] and tests with verifies. Compiled doctests for public lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Capture only unique full citations, indexed by exact locked pin in BTreeMap, then full citation in byte order. Save one captured document digest per physical document; retain separate fragment-bearing addresses when distinct facts of one file were cited (wire has address+sha256, not a document/citation split). Never drop a distinct fact. Reject self/version/unlocked/in-place through existing capture_origin. Require consistent digest for multiple captures of same package/document. Validate all captures and ChangeManifest before create_child_exclusive. In home.rs pass selected.selected.as_str() into ChangeContext::for_node; format its trusted selected_node into manifest_text instead of the literal dot. Root remains dot. In capture.rs expose the already resolved, normalized slot-relative path (not a host path) with the slot-record digest so grouping is by locked pin and physical file; do not extend any persisted or JSON row.
2. Update generated_id seed to take joined ordered citations (empty string for local). Build manifest_text with bound rows in stable order; keep local intent literal below with final LF; multi-origin intent repeats current Origin: lines in capture order. Replace the New variant doc in cli/change.rs with `Create a local change or capture installed origin fact addresses.` Document reader floor in --from help and local manifest comment, not machine report. Keep normative intent and acceptance role rows unchanged.
3. Test foundation_local_scaffold on bare group=org.consumer/name=demo project with UserScratch, no registry/lock: exit 0, tree exactly three files, real saved reader accepts origins=[], no delta/work. In separate ChangeWorld, install a second fixture copied from payments as org.example/billing with name changed and FEAT-004.md retained; before installing payments give FEAT-004.md two real facts DELIVERY and RETRY so the slot record covers both. Supply both fragments, DELIVERY twice, and billing once in reverse order. Assert two pinned packages; payments has exactly two byte-sorted full addresses, both with the one recorded file digest, and billing has its own citation. Scaffold in a selected nested member too; assert wire selected_node equals its workspace-relative spelling, root untouched, then run change show and check against that member. Assert correct slot digests, one-origin existing test unchanged. Last invalid --from refuses with no change directory. Existing --id refuses byte-identically.
```text
# EU payouts

Describe the intended change here.
```
4. Change only the start-tag status from spec/done to impl/done on `PROP-071#CHANGE-SCAFFOLD` in the listed PROP files.

**Not in this entry.** Origin editing, auto-writing work/delta, or fetching captures.

Entries that write `crates/vibe-cli/src/cli/change.rs`, `crates/vibe-cli/src/cli/change/write.rs`, `crates/vibe-cli/src/commands/change/new.rs`, `crates/vibe-cli/tests/cli_change_new.rs`, `vibevm/vibespecs/common/PROP-071-change-bindings-and-closure.xml`, `crates/vibe-cli/src/commands/change/home.rs`, `crates/vibe-requirements/src/change/capture.rs`, `crates/vibe-cli/tests/change_support/mod.rs` run one after another.
