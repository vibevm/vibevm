# SLOP-TRACK-D-ENGINE-2

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Locate items by symbol rather than line number.

**Outcome.** A destructive diff cannot advance on an author’s own review or on clearance for different bytes.

**Write.** `crates/vibe-workflow/src/tracks/deslop.rs`, `crates/vibe-workflow/src/tracks/deslop/skeptic.rs`, `vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml`, `vibevm/vibespecs/changes/adopt-slop-track-d-engine-2/**`, `crates/vibe-workflow/src/trust.rs`, `crates/vibe-workflow/src/trust/tests.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workflow --lib skeptic_clearance_binds_independent_review_to_actual_diff`

**Depends on.** `SLOP-TRACK-D-ENGINE-6`, `WF-FRONTIER-ENGINE`, `VIBESDD-1015-PACK`

**Read first.** `vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml` — SLOP-COLD-SKEPTIC; `crates/vibe-workflow/src/tracks/deslop.rs` — expanded cohort and destructive frontier; `crates/vibe-workflow/src/gates.rs` — architectural prerequisite refusals. M1 ring-backed local trust anchor and detached decision domain.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-COLD-SKEPTIC`. Status: SLOP-COLD-SKEPTIC becomes impl/done in this entry.

**Decisions already made.**
- Build standalone packet from D-1 held material and D-3 observations: step, candidate/base, intent, bounded members/area, both raw diffs, before/after source and tests, callers, local edges, unknown consumers, named probes/results. Ask: “Find a lost invariant or distinguishing input; identify its surviving guard or what remains unsupported.” Derive trigger from actual retirement, verifier loss, protected interface, destructive DCE/DTE, merge/demotion/tautology; never model or author label. Reference the sealed optional Antigravity lead / external Claude Code reviewer profile without changing or executing it.
- `verify_skeptic(local_trust, held_effect, packet, review)` recomputes packet bytes/digest. Resolve author from an independently trusted capture bound to base, candidate, author principal and creation session. Verify detached Ed25519 with M1's `ring`/user-local `~/.vibe/trust/workflow-signers.toml` and authenticated signer roles, or independently recorded local verifier attestation over identical bytes (never an imported claim). M1’s key table supplies only id/public_key_hex. Reuse its key lookup through a crate-private verify-framed-bytes method; do not extend the owner decision domain or interpret an arbitrary key as a fresh session. For an agent require an independently owner-signed session certificate (`vibe-reader-session/1`, project, role, principal, session, reviewer public key, base, candidate, packet hash) and reviewer signature under that exact key. Author capture uses a separate author domain and locally recorded identity. An owner review uses a pinned owner signature directly. No caller-controlled trust root. Frame `vibe-skeptic-review/1` then length-prefixed UTF-8 fields in order: project, base, step, candidate digest, packet digest, reviewer kind/principal/session, finding, distinguishing input, surviving guard, disposition. Fresh-agent route: attest new session and principal distinct from author, not just renamed labels. Explicit owner route: independently authenticated owner reviewing this packet in the review domain, separate from approval of an effect. Fail closed if there is no local independent trust path.

**Tests and steps.**
1. Bind findings to actual proposed material, reject generic or unresolved review with `WF-SKEPTIC-REQUIRED` under every level. Enforce at destructive frontier before any instruction; a changed packet or base requires a new signature/review. Use local verifier's own file/digest lookup for claimed surviving guard and checked witness.
2. Use in-memory test anchors and deterministic signed fixtures; no live service. Remove equality test with essential-contract label. Exercise forged reviewer identity, relabeled same author/session, copied owner gate signature, valid signature over different packet, unresolved equality loss under yolo, unsigned imported automatic/human claims. On corrected bytes verify separate fresh-agent and explicit owner responses; mutate base and diff to invalidate both. No self-issued fresh-session attestations.

**Completion gate.** Add a real `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-COLD-SKEPTIC", r = 1)]` on the executing acceptance test. Run all checks above before the host change. In `vibevm/vibespecs/changes/adopt-slop-track-d-engine-2` scaffold `change new`, pin the then-current enclosing `review` section, preserve every sibling ID and byte, and replace only `<SLOP-COLD-SKEPTIC fact="true" status="spec/done" requires="implementation,verification">` with `<SLOP-COLD-SKEPTIC fact="true" status="impl/done" requires="implementation,verification">`. Review actual diff and coverage, plan-only, apply and close; verify resulting bytes. Never edit the host XML directly or reuse another entry’s change directory.

**Size and gates.** Baseline existing Write files: vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml: 53; other paths absent. Recount prerequisite-created modules. Budget (authored lines including tests, fixtures and fold scaffold): 205 verification + 215 tests/fixtures + 55 fold; hard limit 500 changed authored lines and 600 physical lines per Rust file. Only machine-sealed recordings excluded. Use exact spec URI(s) above for scope and implementation edges, doctests for public lib.rs items, spec-linked errors, no domain unwrap/expect; cargo fmt, clippy -D warnings and no new conform findings. Lead owns specmap regeneration.

**Not in this entry.** No direct baseline edits, sealed-package changes, legacy eval regeneration or unrelated commands.

Entries that write crates/vibe-workflow/src/tracks/deslop.rs run one after another.
Entries that write crates/vibe-workflow/src/tracks/deslop/skeptic.rs run one after another.
Entries that write vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml run one after another.
Entries that write crates/vibe-workflow/src/trust.rs run one after another.
Entries that write crates/vibe-workflow/src/trust/tests.rs run one after another.
