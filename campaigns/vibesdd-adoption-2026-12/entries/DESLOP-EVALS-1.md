# DESLOP-EVALS-1

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Locate items by symbol rather than line number.

**Outcome.** A mixed-track manifest registers offline cases and a pure grader consumes trusted Rust captures.

**Write.** `fixtures/vibesdd-adoption-evals/manifest.toml`, `fixtures/vibesdd-adoption-evals/check.py`, `crates/vibe-cli/tests/vibesdd_deslop_evals.rs`, `crates/vibe-cli/tests/adoption_eval_support/mod.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test vibesdd_deslop_evals deslop_shared_manifest_and_capture_contract && python3 -I fixtures/vibesdd-adoption-evals/check.py --verify-manifest`

**Depends on.** `SLOP-TRACK-D-ENGINE-5`, `SLOP-TELEMETRY-RATCHET-2`

**Read first.** `vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml` — DESLOP-EVAL-CORPUS; `fixtures/vibesdd-evals/check.py` — reference style only: tree, capture, score and check_full_case; `crates/vibe-workflow/src/tracks/deslop.rs` — destructive frontier; `crates/vibe-requirements/src/change/fold/effect.rs` — Working::apply and remove; `crates/vibe-publish/src/compat/compare.rs` — compare and AnchorRow; `crates/vibe-workflow/src/tracks/deslop/fold.rs` — pinned operation planning. `crates/vibe-cli/tests/vibesdd_eval_support/collect.rs` (read-only comparison).

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-095#DESLOP-EVAL-CORPUS`.

**Decisions already made.**
- Shared M3/M4 schema: `manifest.toml` starts `schema = 1`, followed by additive `[[cases]]` tables with `id`, `track = "deslop" | "mig"`, and `dir` (one relative case directory). No ids array, magic case total or default all-case Python execution. An empty initial registry is valid until case entries land. Verify unique IDs and directories, valid track, no missing/unregistered case directories, links, traversal or escapes. Append without replacing earlier registrations. Production `--verify-manifest` checks all tracks; test with mixed temporary manifest+directories, not fictitious production cases.
- Rust is the only executor: fresh `CARGO_BIN_EXE_vibe`, offline local settings, fresh disposable consumer per arm; never run case-supplied scripts/argv. Common test support `capture(case,arm,command)` and `grade(case,run)` for both tracks. `RUN_DIR/run.json` schema 1 `{schema,case_id,track,arms:[{id,commands:[{argv,exit,stdout,stderr}],artifacts:[{role,path,sha256}]}]}`. stdout/stderr are relative captured files present in artifacts; include role-tagged actual before/after bytes, raw diffs (explicit empty when applicable), wire reports and named test outputs. Reject missing/duplicate IDs, roles, paths or digest/content mismatch; expected role sets are oracle-owned per arm. Different branches never overwrite one another.

**Tests and steps.**
1. Implement isolated, read-only `python3 -I fixtures/vibesdd-adoption-evals/check.py <CASE_ID> <RUN_DIR>` and `--verify-manifest`. Strict stdlib grader resolves oracle from trusted suite dir, no subprocess, binary argument, shell, import from case/run or writes. Compare actual content to independent oracle, not self-reported verdicts/hashes. Rust feeds each case to grader; all-track suites are Rust dispatch, not Python CLI. Provide additive case grader registration for M4.
2. Test mixed scratch DESLOP/MIG registry, duplicate ID/dir, unknown track, missing/unsafe dir, tampered stream, wrong case ID, outside-run path and missing oracle artifact. Seed test evidence with a real built-binary read-only operation; ensure checker never executes a trap present in run dir and leaves all bytes unchanged. No DESLOP-01 obligations or corpus status claimed here.

**Size and gates.** Baseline existing Write files: none; other paths absent. Recount prerequisite-created modules. Budget (authored lines including tests, fixtures and fold scaffold): 135 grader + 140 Rust helper + 150 tests/manifest; hard limit 500 changed authored lines and 600 physical lines per Rust file. Only machine-sealed recordings excluded. Use exact spec URI(s) above for scope and implementation edges, doctests for public lib.rs items, spec-linked errors, no domain unwrap/expect; cargo fmt, clippy -D warnings and no new conform findings. Lead owns specmap regeneration.

**Not in this entry.** No direct baseline edits, sealed-package changes, legacy eval regeneration or unrelated commands.

Entries that write fixtures/vibesdd-adoption-evals/manifest.toml run one after another.
Entries that write fixtures/vibesdd-adoption-evals/check.py run one after another.
Entries that write crates/vibe-cli/tests/vibesdd_deslop_evals.rs run one after another.
Entries that write crates/vibe-cli/tests/adoption_eval_support/mod.rs run one after another.
