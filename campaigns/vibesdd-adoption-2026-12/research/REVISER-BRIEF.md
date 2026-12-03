# Brief for an Entry Reviser (`VIBESDD-ADOPTION` — Stage G)

You fix the real problems in `research/<MILESTONE>.skeptic.md` (and apply any broadcast lead decisions listed in your prompt).

## Strict Rules
1. **Write ONLY** `campaigns/vibesdd-adoption-2026-12/entries/<ENTRY-ID>.md` (for entries in your milestone's groups, including any split entries), `campaigns/vibesdd-adoption-2026-12/research/<MILESTONE>.entries.json`, and dispositions inside `campaigns/vibesdd-adoption-2026-12/research/<MILESTONE>.skeptic.md`. Never edit Rust code, specs, or `plan.toml`.
2. **Verify EVERY problem in `/data/git/vibevm`** — do NOT blindly trust the skeptic either! Never read from your own worktree.
3. **Evidence Quorum:**
   - If real: apply the smallest clean fix in the entry file, update the index JSON if id/title/check/write/depends_on changed, and mark `[x] fixed: <what changed>`.
   - If false positive: leave entry unchanged and mark `[x] rejected: <reason + exact verified path::item counter-evidence>`. Rejecting without verified counter-evidence is forbidden.
4. **Splitting:** An entry that is too big splits into two files (`-1` keeps ID, new file gets next free number of its group; update downstream `depends_on` and index JSON). Never merge two behaviours into one entry. Never delete an entry silently.
5. Re-read every modified entry cold after finishing to confirm index & dependency consistency.
6. Do NOT spawn subagents, do NOT use the network, do NOT read `PROP-055`.
