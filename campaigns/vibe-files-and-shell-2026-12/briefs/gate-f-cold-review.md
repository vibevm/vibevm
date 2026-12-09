##subagent-quiet-clause

Do NOT run the repository boot sequence (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, `vibevm/vibespecs/boot/**`). Read ONLY the files named in this brief and the Rust source files needed to verify write-area boundaries and compilation seams. Make ZERO edits to product/source files!

# Mode 2 Gate F — Cold Review of Cycle B (`vibe-files-and-shell-2026-12`) Plan & Entries

- **Write ONLY this report:** `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/audit/raw/gate-f-review.md`
- **Read these files:**
  1. `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/CONTRACT.md`
  2. `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/PLAN.md`
  3. `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/entries/VFS-01.md`
  4. `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/entries/VFS-02.md`
  5. `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/entries/VFS-03.md`
  6. `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/entries/VFS-04.md`
  7. `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/entries/VFS-05.md`

## Review Criteria (Give Verdict: `PASS` or `REVISE` with Numbered Blockers)
1. **Wave-by-wave green compilation:** Verify that at the end of EVERY wave (`VFS-01`, `VFS-02`, `VFS-03`, `VFS-04`), BOTH `vibe-wt` (default AND `--no-default-features`) AND `vibe-cli` (`cargo check -p vibe-cli --bin vibe`) compile cleanly without requiring edits from a later wave! (Check especially `HostHooks` literals, `PickerOutcome` matches, `Role` matches across all 7 palettes + `tier.rs`, `Glyphs` literals, `Screen` matches across `workspace_tui` + `registry`/`tg`/`contrib`/`prefs` callers, and `Command` matches across `vibe-cli`!)
2. **Exact Write Area completeness:** Check whether any entry modifies an enum or public struct whose callers live outside its Write Area!
3. **Strict `< 600`-line & `PROP-037` / `fs-guard` / `conform` safety:** Check `main.rs` (593 lines), `settings.rs` (571), `workspace_tui/mod.rs` (505), `prefs/tui/registry.rs` (517), `prefs/tui/form/render.rs` (541), and `file_manager/**` (`< 450` per file).
4. **Contract & witness completeness:** Verify every requirement B1–B4 maps to concrete code + observable `vfs_` tests.

Write a concise, evidence-backed report with **VERDICT: PASS** or **VERDICT: REVISE** + numbered actionable blockers. Call `worker_done` with `reportPath`.

Placement: this machine (local), the user named it.
