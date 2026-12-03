# WF-CORE-MODEL-2

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** A consumer resolves its control level and scan policy from a strict versioned project file without modifying it.

**Write.** `crates/vibe-workflow/src/lib.rs`, `crates/vibe-workflow/src/control.rs`, `crates/vibe-workflow/tests/control.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workflow --test control policy_precedence_is_closed -- --exact`

**Depends on.** WF-CORE-MODEL-1

**Read first.** `crates/vibe-workflow/src/model.rs` (ControlLevel, AutoControlMode), `crates/vibe-workflow/src/error.rs` (WorkflowErrorCode), `crates/vibe-safefs/src/file/bounded.rs` (Project::read_file_bounded), `vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml` (control).

**Spec.** <spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONTROL-LEVELS>.

**Decisions already made.**
- Target ≤500 changed authored lines; maximum 600 lines per Rust file. Use `specmark::scope!` and `#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONTROL-LEVELS")]` with the exact Spec URI, doctests on public items in `src/lib.rs`, no `.unwrap()` or `.expect()` in domain code, `cargo fmt`, clippy `-D warnings`, zero new conform findings. Lead regenerates `specmap.json`.
- lib.rs is new since baseline (0); control.rs and test new (0). `pub struct ProjectPolicy { pub schema: u32, pub control_level: ControlLevel, pub allow_yolo_override: bool, pub auto_control: AutoControlMode, pub ratchet_baseline: String }`; absent file uses defaults, present file requires schema = 1 with non-schema keys individually defaulted. `deny_unknown_fields`; duplicate keys, unsafe baseline paths, unsupported schema or bad enums return `WF-INVALID-STATE`. Never create the project file when absent.
- `ProjectPolicy::load(root: &vibe_safefs::Project) -> Result<Self, WorkflowErrorCode>`; held-root read `vibevm/workflow.toml` (64 KiB cap); distinguish absence from unreadable data. `level(&self, cli: Option<ControlLevel>, session: Option<ControlLevel>) -> Result<ControlLevel, WorkflowErrorCode>`: reject explicit CLI Yolo under a false override flag before fallback, then cli > session > project > built-in. `scan(&self, mode: Option<AutoControlMode>, baseline: Option<&str>) -> Result<(AutoControlMode,String),WorkflowErrorCode>` resolves scan-time overrides anew; require a portable project-relative baseline. Persist effective level only on session creation; do not reinterpret a resumed session as a new invocation.

**Tests and steps.**
1. Export `pub mod control;` and implement the loader and methods with this exact default document as the value oracle, not as an install or startup write:
```toml
schema = 1
control_level = "yolo-arch-guard"
allow_yolo_override = true
auto_control = "advisory"
ratchet_baseline = "vibevm/slop-ratchet.json"
```
2. In `policy_precedence_is_closed` use a tempfile consumer; exercise absent file, only `schema = 1`, CLI strict over session yolo over configured guarded level, and the same three layers with the first two removed. Set allow_yolo_override=false and assert explicit yolo refuses, without returning strict or changing the file. Verify scan override `enforce-ratchet` plus `policy/ceiling.json`.
3. Test missing schema, schema=2, `typo=true`, control `automatic`, auto_control `block`, duplicate schema and `../ceiling.json`; expect `WF-INVALID-STATE`, file bytes unchanged. Leave project `work.toml` and the session policy file unrelated.

**Not in this entry.** Gate classification, provenance, CLI aliases and status flip.

Entries that write crates/vibe-workflow/src/lib.rs run one after another.
