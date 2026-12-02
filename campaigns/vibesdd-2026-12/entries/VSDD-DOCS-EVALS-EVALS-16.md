# VSDD-DOCS-EVALS-EVALS-16

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The standalone grader dispatches each frozen ID to trusted verifier code and refuses missing verifiers or unreviewed oracle and control bytes.

**Write.** `fixtures/vibesdd-evals/check.py`, `crates/vibe-cli/tests/vibesdd_eval_dispatch.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test vibesdd_eval_dispatch standalone_dispatch_fails_closed -- --exact`

**Depends on.** `VSDD-DOCS-EVALS-EVALS-1`

**Read first.**
- `fixtures/vibesdd-evals/check.py`: frozen ids, check_case, main, fixed denominator.
- `crates/vibe-cli/tests/vibesdd_eval_grader.rs`: synthetic format tests only.
- `vibevm/vibespecs/common/PROP-092-vibesdd-lessons-evals-and-trials.xml`: EVAL-CORPUS-LAYOUT and EVAL-DETERMINISM.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-CORPUS-LAYOUT`, `spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-DETERMINISM`. No promotion.

**Decisions already made.** The checker and its reviewed sibling Python files are trusted program code; all case directories are untrusted data. No case code, plugins, shell, dynamic imports by case path, network or evidence generation. No new library API. Keep patch ≤180 lines; scope/verify EVAL-DETERMINISM; cargo fmt, clippy -D warnings. Lead owns specmap.json.

**Tests and steps.**
1. Keep `check_case` for generic receipt integrity and literal predicates. Add `check_full_case(case)` to the standalone CLI path: immutable table from the twelve literal IDs to fixed ordinary sibling files `verify_01.py` through `verify_12.py` (not inside any case). Use stdlib importlib.util.spec_from_file_location with a fixed internal module name and absolute trusted path (no sys.path manipulation). Load only the exact regular non-linked files anchored beside the trusted checker, independent of cwd and of the corpus under audit. Reject absent verifier per case; missing cases/verifiers must not prevent reporting all twelve rows. Never search for modules in fixtures, load input/setup.py, or interpret checker paths from case data. Suppress bytecode writes before loading modules; no cache directories may pollute the case denominator.
2. Each case entry owns its numbered verifier, two reviewed hex constants (SHA256 of literal oracle.json and frozen input/tools.json), and `verify(case, arm)` returning separate integrity and task results. Dispatcher checks both file digests *before* scoring either arm, calls generic and case checks on both actual captures; require valid collection on B and C, complete expected observations on C, report genuine B task misses separately. Missing verifiers fail closed during incremental landing. Keep denominator and stdout schema unchanged. Synthetic generic parser regression remains separate.
3. In `standalone_dispatch_fails_closed`, build a private synthetic scratch tree with trusted test verifier and fixtures. Exercise the actual Python CLI: never execute a sentinel `verify_01.py` or setup.py under the case; fail on missing/symlinked trusted verifier, altered oracle plus correspondingly edited observation/receipt, or altered pinned controls even in both receipts. Assert exact affected row and denominator 12; no positive corpus result from synthetic fixtures. Case entries separately exercise genuine positive paths and relational corruption through `check_full_case`; join covers the real full command.

**Not in this entry.** Implementing twelve domain oracles, creating any case evidence, or changing spec status.

Entries that write fixtures/vibesdd-evals/check.py run one after another.
