# VSDD-PROCESS-GATES-5

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The CLI accepts --with-gates and preserves the exact legacy JSON and text output when it is omitted.

**Write.** `crates/vibe-cli/src/cli/process.rs`, `crates/vibe-cli/src/commands/process.rs`, `crates/vibe-cli/tests/cli_process_status.rs`, `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`, `vibevm/vibespecs/common/PROP-084-process-status.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_process_status cli_gate_flag_controls_protocol_and_text`

**Depends on.** `VSDD-PROCESS-GATES-4`, `VSDD-FOUNDATION-PREP`

**Read first.**
- `crates/vibe-cli/src/cli/process.rs`: ProcessStatusArgs
- `crates/vibe-cli/src/commands/process.rs`: run/pretty serializer and quiet header
- `crates/vibe-cli/tests/cli_process_status.rs`: UserScratch, project, status, snapshot
- `vibevm/vibespecs/common/PROP-084-process-status.xml`: STATUS-REPORT and STATUS-COMMAND
- `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`: PROCESS-STATUS-PROTOCOL

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-STATUS-PROTOCOL`, `spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-STATUS-TEXT`, `spec://org.vibevm.core/vibevm/common/PROP-088#BUILT-IN-DEFAULT-UNCHANGED`, `spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-REPORT`, `spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-COMMAND`, `spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-IS-READ-ONLY`, `spec://org.vibevm.core/vibevm/common/PROP-084#PROCESS-GATES`. Status: `PROP-088#PROCESS-STATUS-PROTOCOL`, `PROP-088#PROCESS-STATUS-TEXT`, `PROP-088#BUILT-IN-DEFAULT-UNCHANGED`, `PROP-084#STATUS-REPORT`, `PROP-084#STATUS-COMMAND`, `PROP-084#STATUS-IS-READ-ONLY`, `PROP-084#PROCESS-GATES` become impl/done in this entry.

**Decisions already made.**
- Add `#[arg(long)] pub with_gates: bool` to ProcessStatusArgs; pass status.with_gates instead of false. Preserve pretty JSON + one LF, normal text, and quiet header-only policy. No top-level command changes.
- Baseline wc -l (0 = new): process.rs=34, process.rs=31, cli_process_status.rs=184, PROP-088-authored-processes-gates-and-bootstrap.xml=40, PROP-084-process-status.xml=91. Keep every src file <600 lines and this patch ≤500 changed lines. New Rust files: first item `specmark::scope!` for the first URI above; public functions `#[specmark::spec(implements = URI)]`; tests `#[specmark::verifies(URI)]`, using literal URIs. Compiled docs for public lib.rs items/public traits, no production unwrap/expect, cargo fmt, clippy -D warnings. Lead regenerates specmap.json.

**Tests and steps.**
1. In commands/process.rs expose no second engine. For refusal preserve one error, no report, exit 1. Gate dissatisfaction is a report, exit 0. Check real binary using the existing UserScratch helper.
2. Add `cli_gate_flag_controls_protocol_and_text` with the following fixture and assertions:
```text
--json process status --change chg-0123456789abcdef0123456789abcdef --with-gates
```
For the existing native fixture use this frozen pretty /1 literal, including the LF immediately after the final brace. Substitute only `@DIRECTORY@` with change_dir(); compare raw stdout bytes, never reserialize the report to construct expected bytes.
```json
{
  "protocol": "vibe-process-status/1",
  "change": "chg-0123456789abcdef0123456789abcdef",
  "directory": "@DIRECTORY@",
  "dialect": "native",
  "edition": null,
  "mount": null,
  "process": "native",
  "artifacts": [
    {
      "id": "intent",
      "state": "done",
      "skipped": false,
      "files": [
        "intent.md"
      ],
      "missing": []
    },
    {
      "id": "acceptance",
      "state": "ready",
      "skipped": false,
      "files": [],
      "missing": []
    },
    {
      "id": "delta",
      "state": "waiting",
      "skipped": false,
      "files": [],
      "missing": [
        "acceptance"
      ]
    },
    {
      "id": "work",
      "state": "waiting",
      "skipped": false,
      "files": [],
      "missing": [
        "acceptance"
      ]
    }
  ]
}
```
With the flag true: /2 with final gates:[], same artifacts and unchanged text. Select authored one-artifact process desk with review-recorded id proof pattern review.md and omit flag; expect /2 and `proof unsatisfied` after artifact lines, exit 0. Malformed selected gate: exit 1, empty stdout, diagnostic once; snapshots equal.
3. On exactly these opening fact tags change `status="spec/done"` to `status="impl/done"`: `PROP-088#PROCESS-STATUS-PROTOCOL`, `PROP-088#PROCESS-STATUS-TEXT`, `PROP-088#BUILT-IN-DEFAULT-UNCHANGED`, `PROP-084#STATUS-REPORT`, `PROP-084#STATUS-COMMAND`, `PROP-084#STATUS-IS-READ-ONLY`, `PROP-084#PROCESS-GATES`. Do not edit their prose.

**Not in this entry.** MCP and bootstrap.

Entries that write crates/vibe-cli/src/cli/process.rs run one after another. Entries that write crates/vibe-cli/src/commands/process.rs run one after another. Entries that write crates/vibe-cli/tests/cli_process_status.rs run one after another. Entries that write vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml run one after another. Entries that write vibevm/vibespecs/common/PROP-084-process-status.xml run one after another.
