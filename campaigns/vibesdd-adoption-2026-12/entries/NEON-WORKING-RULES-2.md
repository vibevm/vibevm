# NEON-WORKING-RULES-2

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** An open lead can audit, freeze owner selections and decompose from on-demand Neon cards without giving workers a second plan.

**Write.** `vibevm/vibepacks/org.vibevm.world/working-rules/v1.0.14/rules/decomposing.md`, `vibevm/vibepacks/org.vibevm.world/working-rules/v1.0.14/rules/neon-audit.md`, `vibevm/vibepacks/org.vibevm.world/working-rules/v1.0.14/rules/neon-decompose.md`, `crates/vibe-cli/tests/wave1_neon.rs`, `vibevm/vibespecs/common/PROP-094-host-adoption-neon-and-accelerators.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test wave1_neon on_demand_freeze_and_decomposition -- --exact`

**Depends on.** NEON-WORKING-RULES-1

**Read first.**
- `vibevm/vibepacks/org.vibevm.world/working-rules/v1.0.14/rules/decomposing.md` — scout, decompose, skeptic, revise; rules 19–33
- `vibevm/vibepacks/org.vibevm.world/working-rules/v1.0.14/rules/with-multi-user-planning.md` — The list is the plan
- `vibevm/vibepacks/org.vibevm.world/working-rules/v1.0.14/rules/lead-bounded.md` — bounded execution list
- `vibevm/vibepacks/org.vibevm.world/working-rules/v1.0.14/rules/worker.md` — packet-only role
- `crates/vibe-cli/tests/wave1_neon.rs` — installed_role_paths
- `vibevm/vibespecs/common/PROP-094-host-adoption-neon-and-accelerators.xml` — NEON-WORKING-RULES-1014

**Spec.** <spec://org.vibevm.core/vibevm/common/PROP-094#NEON-WORKING-RULES-1014>. Status: NEON-WORKING-RULES-1014 becomes impl/done in this entry.

**Decisions already made.**
- The copied decomposition page starts at 212 lines; new cards start at zero. wave1_neon.rs comes from the predecessor (0 lines at planning baseline); PROP-094 is 27 lines. Small edits require neither mode.
- At most 500 changed authored lines; unmodified release copies are not new prose. Rust files stay within 600 lines; `specmark::scope!`, verifying test edges, `#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-094#NEON-WORKING-RULES-1014")]` for gated domain code, no unwrap/expect in domain code, doctests on public lib items, `cargo fmt`, Clippy `-D warnings`. The lead regenerates specmap.json.

**Tests and steps.**
1. Add two relative links in decomposing.md: `[Mode 1: Audit](neon-audit.md)` and `[Mode 2: Decompose](neon-decompose.md)`. No reverse routing into cards from ordinary, bounded or worker pages.
2. Write neon-audit.md: A0 writes audit/SCOPE.md (baseline SHA), audit/GLOSSARY.md, audit/BASELINE.md (observed gates); fresh read-only area scouts, consistency auditor and cold system/UX skeptic work in parallel, peer architect only with permission and availability. Record severity/verification/counter-evidence in audit/TRIAGE.md; verify high findings and limit debate to one rebuttal per contested axis. Concept revision only on request; no product code, normative facts or entries.
3. Put unanswered forks in audit/DECISION-SHEET.md. For each fork write the explicit owner answer to CONTRACT.md before Mode 2; no inferred answer under any control level. Only then confirm the resulting contract at a separate architectural gate. Use this decision table:
```text
Selection missing | strict, yolo-arch-guard, yolo | keep the question open; no Mode 2
All answers recorded | strict, yolo-arch-guard | await human contract confirmation
All answers recorded | yolo | record automatic confirmation, never a human answer
```
4. Write neon-decompose.md: frame contract/design, scout baseline SHA, recover historical intent where present, optional normative Stage D and optional system-design review F0, per-milestone decomposition, mandatory fresh cold entry review F, revision, lead resolution/circulation, dependency/write-area/fail-before-pass-after validation, frozen list and report. Planning only. With stewardship the list is its bound phase/group/atom tree; map `waits for the owner` to `blocked` with the precise question in note; `awaiting-owner` is a workflow pause. Without stewardship do not seek or create a private plan. Only owner-permitted independent sessions or manual fresh-session handoff; no self-review, model, launcher or machine paths.
5. Add `on_demand_freeze_and_decomposition`: install both test consumers, resolve both links from installed decomposing.md; check every table row, audit artifact, F0/F distinction and steward translation. Require no card links, card headings or decision table in either assembled boot or worker/lead-bounded pages. Flip only `<NEON-WORKING-RULES-1014 fact="true" status="spec/done" requires="specification,verification">` to `<NEON-WORKING-RULES-1014 fact="true" status="impl/done" requires="specification,verification">`, preserving `requires` byte-for-byte per `PROP-043#TERMINAL-FOLD-LAW`.

**Not in this entry.** No change to the prior slot or the boot snippets; no prescribed local transport.

Entries that write vibevm/vibespecs/common/PROP-094-host-adoption-neon-and-accelerators.xml run one after another.
