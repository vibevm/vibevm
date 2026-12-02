# VSDD-PROCESS-GATES-1

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Pure gate rules map supplied evidence to ordered, deterministic status and detail fields.

**Write.** `crates/vibe-dialect/src/process/gates.rs`, `crates/vibe-dialect/src/process/gates/cases.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --lib pure_gate_evidence_matrix`

**Depends on.** `VSDD-PROCESS-AUTHORED-3`

**Read first.**
- `crates/vibe-dialect/src/process/gates.rs`: GateDef, GateKind
- `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`: GATE-KINDS, GATE-OBSERVATION

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-088#GATE-KINDS`, `spec://org.vibevm.core/vibevm/common/PROP-088#GATE-OBSERVATION`, `spec://org.vibevm.core/vibevm/common/PROP-088#GATES-ARE-READ-ONLY`.

**Decisions already made.**
- Add GateObservation {pub id:Cow<'static,str>,pub kind:&'static str,pub status:GateStatus,pub detail:String} in that declaration order; derive Debug, Clone, PartialEq, Eq and serde::Serialize on both GateObservation and GateStatus, GateStatus::{Satisfied,Unsatisfied,NotApplicable} serialized kebab-case. Pure function `pub fn observe(id:&str,evidence:GateEvidence<'_>)->GateObservation`; evidence discriminant encodes kind (no kind/evidence mismatch). GateEvidence::{Questions(Option<&[(String,bool)]>), Content{artifact:&str,first:Option<(&str,&[u8])>}, Pins(PinEvidence), Review{pattern:&str,first:Option<&str>}}; PinEvidence::{NonNative,Absent,Rows(&[(String,bool)])}. None questions = nonnative; empty slice = no questions. Boolean true means answered/fresh. Zero syscalls.
- Baseline wc -l (0 = new): gates.rs=0, cases.rs=0. Keep every src file <600 lines and this patch ≤500 changed lines. New Rust files: first item `specmark::scope!` for the first URI above; public functions `#[specmark::spec(implements = URI)]`; tests `#[specmark::verifies(URI)]`, using literal URIs. Compiled docs for public lib.rs items/public traits, no production unwrap/expect, cargo fmt, clippy -D warnings. Lead regenerates specmap.json.

**Tests and steps.**
1. Map question cases to not-applicable (`no native question model`, `no questions`), satisfied (`answered: {count}`), unsatisfied (`unanswered: {ids}`). Pins: nonnative, absent, empty => not-applicable (`no native delta`, `delta.toml absent`, `no operations`); otherwise satisfied `fresh: {count}` or unsatisfied `not fresh: {ids}`. Lists use comma-space in evidence order.
2. Content missing => not-applicable `artifact {artifact} not done`; for matched bytes remove initial XML declaration through first `?>`, first Markdown heading line when first non-space is #, and every complete XML comment even across lines. Inspect bytes, ASCII whitespace, never require UTF-8. Nonempty => satisfied else unsatisfied; detail `artifact {artifact}: {file}`. Review match => satisfied `matched: {file}`, none => unsatisfied `no match: {pattern}`. Use exact kind spellings in PROP.
3. Add `pure_gate_evidence_matrix` with the following fixture and assertions:
```text
<?xml version="1.0"?>
<!-- line one
line two -->
```
In the test instantiate `fn report_member<T: std::fmt::Debug + Clone + PartialEq + Eq + serde::Serialize>() {}` for both types. Assert unsatisfied; append x → satisfied. Separately test indented Markdown heading plus comment only, empty file, bytes [255], and missing artifact. Table-test each question/pin/review branch, nonempty details and exact serialized field order.

**Not in this entry.** Collection of evidence or artifact state transitions.

Entries that write crates/vibe-dialect/src/process/gates.rs run one after another. Entries that write crates/vibe-dialect/src/process/gates/cases.rs run one after another.
