# AI-NATIVE-ACCEL-2

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`.

**Outcome.** Stack observations carry the producer, contained source digest and only the subject revision supported by the captured evidence.

**Write.** `crates/vibe-workflow/src/accelerator/mod.rs`, `crates/vibe-workflow/src/accelerator/intake.rs`, `crates/vibe-workflow/src/accelerator/findings.rs`, `crates/vibe-workflow/tests/ai_native_intake.rs`, `vibevm/vibespecs/common/PROP-094-host-adoption-neon-and-accelerators.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workflow --test ai_native_intake evidence_stays_bound_to_root_and_revision -- --exact && bash tools/cargo-test-ran.sh -p vibe-workflow --test ai_native_accel resolved_family_closures -- --exact`

**Depends on.** AI-NATIVE-ACCEL-1, VIBESDD-1015-PACK-3

**Read first.** `crates/vibe-safefs/src/project.rs::Project`; the resolved lang crates' `health.rs`, Rust CLI `tripwire.rs::run_tripwire`, `rust-ai-native-conform/src/lib.rs` SARIF writer and the installed core `BROWNFIELD-PROTOCOL-v0.1.xml`.

**Spec.** <spec://org.vibevm.core/vibevm/common/PROP-094#STACK-ACCELERATOR-SEAM>. Status: STACK-ACCELERATOR-SEAM becomes impl/done in this entry.

**Decisions already made.** ≤150 lines metrics/Brownfield, ≤130 adapters, ≤190 tests, ≤30 wiring/edges. Scope and verifies/implements edges required; document public API, Rust ≤600 lines, fmt/Clippy `-D warnings`. Nothing runs a stack command or changes consumer files here.

**Tests and steps.**
1. `inspect(root)` opens the selected `vibe_safefs::Project`; pass `&Project` into every intake/adapter alongside the resolved family identity. Use pinned no-follow reads of contained relative files/directories, with bounded sizes; never cwd, following symlinks, or caller-provided JSON rows. Hash the exact bytes read. `Facility { subject_revision: Option<String>, source_sha256: Option<String>, ... }` uses null for absent/unsupported provenance. Retain relative source path and distinguish known zero from absent data. A current-revision join requires coordinate, subject AND verified matching revision. Unversioned `latest.json` may supply attributed historical data with actual source digest but no revision; stale/unbound measurements are `unknown` for the requested revision. Never stamp HEAD onto a report when reading it.
2. Validate producer/schema: Rust `schema:1`, Rust-health note and independent `summary.danger_band_files` / `summary.deviation_debt`; Go/TypeScript family-specific `collector`, `file_length.danger_band`, no inferred debt. Validate contained paths. For Brownfield, resolve core protocol first; inventory `discipline/registry/tests-baseline.json`, sorted `discipline/golden/` files, `discipline/registry/intent.json`, `discipline/registry/debt.json` with path and digest per file. Report observations only, not norms or authorization.
3. Adapt producer-native bytes: SARIF `runs[].results[]` with ruleId and actual artifact locations; Rust tripwire's captured stderr match lines (`pattern  ←  path`), not unevaluable-wire or summary lines. Define a read-only `intake_capture(project: &Project, run: &VerifiedCapture, row: &mut StackObservation)` boundary. The invoking evidence recorder constructs the opaque verified input from its observed command run, not arbitrary supplied rows: retain producer-native stream and independently bound run metadata. The `findings` adapter parses those stream bytes itself. Require trusted run capture (family/producer, argv, subject, observed clean revision before/after, run identity/exit and digest of the original stream) for a revision-bound claim. Accept only manifests/captures tied to that observed producer run; an arbitrary matching caller envelope is not attestation. Absent capture, failed run, wrong producer/revision/digest or no such adapter => unknown, never clean. Descriptors for fast-loop/codemod/tcg remain available without execution.
4. Exercise both real-format fixtures (derive from the named emitters), multi-family, different bytes at the same relative path in two roots in one process, symlink/escape, tampered capture, forged rows, stale/unversioned Rust health, zero vs missing and Brownfield digest. Compare source trees before/after. Only after both exact tests pass change this one fact's status from `spec/done` to `impl/done`, preserving `requires="implementation,verification"` byte-for-byte per `PROP-043#TERMINAL-FOLD-LAW`; no other PROP edits.

Entries that write vibevm/vibespecs/common/PROP-094-host-adoption-neon-and-accelerators.xml run one after another.
