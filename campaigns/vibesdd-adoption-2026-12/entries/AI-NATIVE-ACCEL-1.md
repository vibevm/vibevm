# AI-NATIVE-ACCEL-1

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`.

**Outcome.** The selected consumer advertises stack facilities only for its own resolved package closures.

**Write.** `crates/vibe-workflow/src/lib.rs`, `crates/vibe-workflow/src/accelerator/mod.rs`, `crates/vibe-workflow/src/accelerator/ai_native.rs`, `crates/vibe-workflow/tests/ai_native_accel.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workflow --test ai_native_accel resolved_family_closures -- --exact`

**Depends on.** WF-CORE-MODEL

**Read first.** `crates/vibe-workspace/src/discovery.rs::Workspace::discover_selected`, `crates/vibe-core/src/manifest/lockfile.rs::Lockfile`, the three `org.vibevm.ai-native/{rust,typescript,go}-ai-native/v1.0.13/vibe.toml` family manifests, their locked lang/MCP manifests and the lang tool roster.

**Spec.** <spec://org.vibevm.core/vibevm/common/PROP-094#STACK-ACCELERATOR-SEAM>. Status unchanged.

**Decisions already made.** No core consumer-stack dependency, installer, PATH probe or collector execution. Budget ≤275 lines discovery/model, ≤200 tests/fixtures, ≤25 wiring and edges. New files start at zero; annotate implementation and verifying test, use `specmark::scope!`, document public items; fmt, Clippy `-D warnings`, no unwrap/expect in domain code; Rust files ≤600 lines.

**Tests and steps.**
1. Export `accelerator::inspect(root: &Path) -> Vec<StackObservation>` and select only this consumer. For each family, in Rust/TypeScript/Go order, require its direct manifest requirement and matching lock identity (kind/group/name/compatible version/content hash). Follow the aggregator's exact lang AND MCP edges and their required transitive core closure to matching materialized slots. Never follow source_url to a different project. Absent or unresolved: `available:false`, no measurements or commands; a library build without any stack still succeeds.
2. For verified installed releases derive health, conform, tripwire, fast-loop, codemod and the separate tcg command from that family's actual tools, not from language suffix alone. Return capability descriptors and the resolved core Brownfield protocol when available; unknown version/facility supplies no guessed command. `StackObservation` includes stack/coordinate, version, availability and facilities. Name, argv, subject, relative source, state and optional value are transport-neutral; add `subject_revision: Option<String>` and `source_sha256: Option<String>` defaulting to `None`. Discovery alone never marks a measurement observed.
3. `resolved_family_closures`: two selected roots in one process, absent, foreign catalogue/sibling/PATH only, declaration with missing MCP, stale slot identity, and valid multi-family closures. Verify stack-specific descriptors, no writes, and no fabricated measurements. Evidence parsing, joins and the status flip belong to ACCEL-2.

Entries that write crates/vibe-workflow/src/lib.rs run one after another.
