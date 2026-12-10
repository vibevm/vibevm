# Vision: Stealth Projects × 4 Processes (VibeSDD, Classic, OpenSpec, SpecKit) × Full Worktree Synergy

Campaign: `stealth-dialects-worktrees-2026-12`
Pinned baseline: `a11688fd21ed545353bd4f9d51bfd32e62f8665f`

## Core Requirements (Owner Directive 2026-12-10)
1. Support BOTH stealth dialect variants for OpenSpec (`openspec/2.2`) and SpecKit (`speckit/1.4`):
   - **Variant A — `Isolated Stealth` (`anchor = "project"`):** `vibe.toml`, `vibevm/`, AND `openspec/` (or `specs/` + `.specify/`) live out-of-tree in `<vibe_dir>` (slot or external `location.toml`). Source repo stays 100% clean.
   - **Variant B — `Overlay Stealth` (`anchor = "target"`):** Team's `openspec/` (or `specs/` + `.specify/`) stays in the source Git repo (and varies per branch/worktree!), while `vibe.toml`, `vibevm/`, `vibe.lock`, `vibedeps/`, and per-worktree lowered mirrors live out-of-tree in `<vibe_dir>`.
2. Add 4-way **Process Mode** selector in `vibe init` (with bilingual EN/RU `[F1]` help explaining what each is, pros/cons, and why it matters):
   - `VibeSDD` (default)
   - `VibeVM Classic`
   - `OpenSpec + VibeVM Extensions`
   - `SpecKit + VibeVM Extensions`
3. In modes supporting Variant A vs Variant B (Stealth + OpenSpec / SpecKit), interactively offer **Isolated Stealth** vs **Overlay Stealth** with smart defaults (auto-detect existing `openspec/` or `.specify/`/`specs/` in `<source_dir>`) and bilingual `[F1]` help.
4. Full synergy across ALL combinations with `vibe worktree` (`vibe-wt`, `vwt`, `vibe wt switch`, `--child`, `agent`, `remove`, `hydrate`, `materialize-local`, `vibe check`, `vibe change`, `vibe install`, `vibe where`).
5. Empirical behavioral verification on cold subagents across all combinations (VibeSDD, Classic, OpenSpec A/B, SpecKit A/B, multi-worktree isolation).
