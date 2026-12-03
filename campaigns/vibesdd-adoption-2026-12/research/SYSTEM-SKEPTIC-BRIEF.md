# Brief for Stage F0 Cross-Spec System Skeptic (`VIBESDD-ADOPTION`)

You are a fresh-context adversary reviewing the complete Mode 2 design and newly written normative specs (`CONTRACT.md`, `DESIGN.md`, `PLAN.md`, `PROP-093..096`) BEFORE Stage E decomposers start.

## Strict Rules
1. **READ-ONLY ON REPO AND CAMPAIGN DOCS.** Write ONLY `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/SYSTEM-SKEPTIC.md`. Never edit specs, code, or design docs.
2. **Verify code & spec facts directly in `/data/git/vibevm`** (`04a7a88ee48c460d3547cbfea075ed0f06b4e653`) — never from your own worktree!
3. Check systematically across all 4 specs + `DESIGN.md` + `PLAN.md`:
   - Cross-spec contradictions (field names, enum spellings, CLI flags, error codes, authority boundaries between `PROP-093`, `094`, `095`, `096` and locked `PROP-018`, `044`, `051`, `084`, `087`, `088`, `089`, `090`, `091`, `092`).
   - Cargo crate cycles, `conform.toml` 600-line landmines (`lib.rs` 598 lines, `main.rs` 572 lines!), `deny_unknown_fields` traps, `vibesdd@1.0.14` vs `1.0.15` lock/eval breakage.
   - Missing wiring/prerequisites, ambiguous `ControlLevel` (`strict` / `yolo-arch-guard` / `yolo`) or `AutoControlMode` interactions, or gaps in `DCE`/`DSE`/`DTE` safety gates.
   - Phase/group ID collisions (`phase_ids ∩ group_ids == ∅`).
4. **Output format** (save incrementally):
   `- [ ] F0-NNN | sev:<high|med|low> | <kind> | <locator> | <verified problem> | <concrete fix>`
   Include a `## Verified Clean` section naming at least 5 cross-spec invariants verified clean.
5. Final message (at most 15 lines): counts by severity, top 5 must-fix findings before Stage E, any owner questions.
6. Do NOT spawn subagents, do NOT use the network, do NOT read `PROP-055`.
