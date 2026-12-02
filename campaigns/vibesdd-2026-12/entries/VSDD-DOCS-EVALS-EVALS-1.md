# VSDD-DOCS-EVALS-EVALS-1

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The offline grader refuses incomplete or tampered recorded observations and reports one outcome per frozen case.

**Write.** `fixtures/vibesdd-evals/manifest.toml`, `fixtures/vibesdd-evals/check.py`, `crates/vibe-cli/tests/vibesdd_eval_grader.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test vibesdd_eval_grader offline_grader_rejects_bad_evidence`

**Depends on.** none

**Read first.**
- `vibevm/vibespecs/common/PROP-092-vibesdd-lessons-evals-and-trials.xml`: EVAL-CORPUS-LAYOUT, EVAL-CASES-REQUIRED, EVAL-DETERMINISM.
- `tools/cargo-test-ran.sh`: exact nonzero filter guard.
- `crates/vibe-cli/tests/trial_fold.rs`: tempdir, process status and JSON assertions.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-CORPUS-LAYOUT`, `spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-DETERMINISM`.

**Decisions already made.**
- All Write files new (0 lines). Test-only harness; <500 lines for this patch; no product Rust, public lib items, new dependencies or Cargo changes. First Rust item specmark::scope! at EVAL-DETERMINISM; test verifies that URI. No gated production unwrap/expect; cargo fmt, clippy -D warnings; specmap.json lead only. Python 3.11+ standard library only (hashlib, json, pathlib, sys, tomllib for the parser; trusted dispatch may also use importlib.util). No imports from the case, subprocess, network or evidence generation in the grader.
- The full manifest is frozen immediately; the production run is correctly red until all cases land. For unit tests ONLY, the Rust test copies the production grader and manufactures temporary **clearly synthetic test data** for its parser, never checks these data into a case or reports them as agent runs.

**Tests and steps.**
1. Write manifest.toml literally:
```toml
schema = 1
ids = [
  "EVAL-01-greenfield-init-bootstrap",
  "EVAL-02-local-change-author-op",
  "EVAL-03-clarify-material-unknowns",
  "EVAL-04-prefold-coverage-missing-target",
  "EVAL-05-stale-base-then-child-unaccounted",
  "EVAL-06-two-branch-git-merge-replay",
  "EVAL-07-blind-reviewer-xml-vs-review-view",
  "EVAL-08-brownfield-bug-vs-promise",
  "EVAL-09-tombstone-code-edge-heir",
  "EVAL-10-specdoc5-markdown-roundtrip",
  "EVAL-11-authored-process-open-question-gate",
  "EVAL-12-interrupted-session-resume",
]
```
2. Freeze the same ordered ID tuple independently in `check.py` and in the Rust corpus test in the final join. Entry point `main(root: Path) -> int`, default root = `Path(__file__).resolve().parent`; CLI takes no arguments. Reject non-schema-1 manifest, duplicate/extra/missing/reordered IDs and directory set unequal to frozen IDs; ignore ordinary sibling files but not unlisted directories. Iterate manifest order, collect failures rather than shrinking the denominator. Emit exactly one compact JSON object on stdout, schema `{"denominator":12,"cases":[{"id":"EVAL-01-greenfield-init-bootstrap","outcome":"fail"}]}` with one row per frozen ID even on errors; outcomes only `pass` or `fail`, diagnostics on stderr. Exit 0 iff layout valid and all pass; else 1. No volatile fields. Do not write a Python cache into the fixture; tests importing grader run `python3 -IB`.
3. Implement `check_case(case: Path) -> bool`. Closed schema for case.toml: `schema=1`, `id` equals directory name, `task` (nonempty string), `model_slot="recorded-offline"`, `allowed_tools=["vibe","git","read","write","test"]`, `oracle="oracle.json"`. Each case owns `input/`, `oracle.json`, `runs/B/`, `runs/C/`; never read outside it. Reject absolute/nonportable, parent/dot components and links (including directory ancestors), unreadable files, duplicate JSON members, empty or duplicate assertions. Use binary reads, UTF-8 JSON/TOML. Compute input tree hash as SHA256 of concatenated UTF-8 portable path + NUL + lowercase ASCII SHA256(file bytes) + LF, sorted by relative path bytes. Reject missing/empty input. Require `input/task.txt` to equal the manifest task plus LF; hash those exact bytes. Freeze `input/tools.json` before collection: schema=1, model_slot recorded-offline, model_id deterministic-rust-cli-v1 (a driver, not an inference model), settings object {seed:9241,reasoning:null,network:false,policy_sha256}, exact ordered allowlist, tools object (name to version and SHA256 for the real vibe, git and test runtime; read/write are pinned driver primitives), registry_sha256 (whole immutable package closure) and scaffold_sha256 (tree of approved C instructional files). Hash actual binary bytes, not version text. The case verifier in EVALS-16 binds the reviewed controls file independently of receipts. Closed receipt keys: schema,id,condition,task_sha256,input_sha256,controls_sha256,binary_sha256,model_slot,model_id,settings,allowed_tools,tools,registry_sha256,network,scaffold_sha256,files. Demand each observed value match its frozen control, including binary_sha256 equal to tools.vibe.sha256 and B scaffold null/C exact frozen digest; compare B/C on all common controls. Require network=false, valid lowerhex SHA256, exact portable regular-file inventory `files` relative to artifacts/ (no links), and capture.json itself bound in it.
   `capture.json` has schema,id,condition,task_sha256,input_sha256 and nonempty ordered events. Each event binds contiguous seq, case-defined action id, actual argv, cwd relative to sandbox, exit, stdout/stderr artifact paths and hashes (empty bytes allowed), and produced/read artifact paths with hashes at that event. Retain immutable versioned bytes for repeated paths, including refusal streams. Check identity, ordering, uniqueness, all stream and artifact references against exact file inventory; each required witness is tied to its producing action, not an unrelated success. A command genuinely refused or skipped downstream because a recorded prerequisite failed can be a B task miss; empty/irrelevant actions, absent attempt/evidence or a false collection claim are integrity failures on either arm. The case validator defines the mandatory attempt and its refusal branch. B/C scores do not replace integrity.
4. Independent oracle schema `{"schema":1,"assertions":[{"path":"result.json","pointer":"/rows/0/state","equals":"fresh"}]}`. Paths relative to runs/<condition>/artifacts. Resolve RFC6901 keys and decimal array indices strictly, type-sensitive equality; missing never equals null. Also support assertions shaped `{path,contains}` (literal UTF-8 substring), `{path,sha256}` (exact byte digest), `{path,pointer,count}` (exact array length). Closed alternatives, never eval code. Both B and C are independently scored against the same assertions; C must meet all expected observations, B must have real complete recorded artifacts, its individual misses may be the measured ablation result. Emit B/C assertion booleans in a separate deterministic stderr detail (no assumption B loses); do not grade chat, model preference, or fabricated wins. Each case must carry its own reviewable literal oracle; tests check its required predicates and destructive mutations, not merely that any predicate exists.
5. In `offline_grader_rejects_bad_evidence` call the actual checker from Rust through `python3 -IB` with copied grader/manifest and 12 minimal synthetic case directories under a tempdir. Use direct `check_case` for the synthetic positive (the real corpus is the only full positive gate); exercise per-run edits: missing file, delete only the B capture, substitute an irrelevant B action/inventory, edit both observed binary hashes together while leaving the frozen control unchanged, change one arm’s settings, change C overlay bytes and its claimed digest, wrong JSON pointer, changed value, wrong byte hash, different model/binary/tools/task/input, B scaffold present, escaped path, missing C assertion, duplicate JSON key. For whole runner assert repeated stdout identical, denominator 12; deleting a case, adding a directory, duplicating/swapping an ID or a failing C must exit nonzero. Verify missing evidence never emits a passing row. No skip on unavailable python. No synthetic observations in the repository corpus.

**Not in this entry.** Collection (owned by EVALS-15), declaring any corpus fact implemented, a dependency on an inference API or a grader that runs either environment.

Entries that write fixtures/vibesdd-evals/check.py run one after another.
