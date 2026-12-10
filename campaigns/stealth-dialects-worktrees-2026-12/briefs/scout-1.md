##subagent-quiet-clause
You are Mode 1 Audit Scout 1 (read-only) for campaign `stealth-dialects-worktrees-2026-12` at pinned HEAD `a11688fd21ed545353bd4f9d51bfd32e62f8665f` in `/data/git/vibevm`.
Do NOT edit product files, do NOT run builds or tests, and do NOT commit.
Write your line-cited report ONLY to `/data/git/vibevm/campaigns/stealth-dialects-worktrees-2026-12/audit/raw/scout-1-dialect-lowering-and-anchor.md`.

Read `/data/git/vibevm/campaigns/stealth-dialects-worktrees-2026-12/VISION.md` first, then inspect:
- `crates/vibe-core/src/manifest/sources*` (or wherever `SourceDescriptor` and `mount_directory` are defined)
- `crates/vibe-workspace/src/install/dialect_mirror.rs`
- `crates/vibe-requirements/src/change/model/dialect.rs`
- `crates/vibe-requirements/src/change/fold/dialect_apply.rs`
- `crates/vibe-requirements/src/change/close.rs` and `pin` / `review` / `replay` dialect callers
- `crates/vibe-check/` dialect mirror / check callers
- `crates/vibe-dialect/src/{manifest,tree,openspec,speckit}` (key entrypoints only)

Answer these 6 questions with exact `file:line` citations:
1. **Exact `SourceDescriptor` schema & validation:** What fields exist on `[[project.sources]]` today (`deny_unknown_fields`?), what defaults apply, and how should an optional `anchor = "project" | "target"` (default `"project"`) be added with 100% backward compatibility for existing `vibe.toml` files?
2. **Every consumer of `source.directory` (read AND write):** List EVERY file:line across `vibe-workspace`, `vibe-requirements`, `vibe-check`, `vibe-cli` that reads a dialect's source directory OR writes back to it (`vibe change pin`, `vibe change apply`, `vibe change close`, `vibe change review`).
3. **Lowered mirror path & concurrency:** Where is `mount_directory` written today (e.g. `vibevm/vibespecs/<mount>` vs `.vibe/mirrors/<wt-hash>/<mount>`)? How does `vibe check` / `vibe spec` / `specmap` discover lowered XML files? What happens if two worktrees (`wt-a` and `wt-b`) share one stealth `<vibe_dir>` in Overlay Stealth (`anchor = "target"`)?
4. **OpenSpec (`openspec/2.2`) vs SpecKit (`speckit/1.4`) differences:** SpecKit uses `directory = "."` (reading `specs/` and `.specify/memory/constitution.md`) whereas OpenSpec uses `directory = "openspec"`. What special edge cases arise for `directory = "."` when `anchor = "target"` points to a large real source repository (e.g. `target/`, `node_modules/`, `.git/`, symlinks, file caps)?
5. **SafeFS & security boundary for `anchor = "target"`:** How do `vibe-workspace` / `vibe-requirements` open the target checkout safely (no-follow, disjointness, canonicalization, refusal when `anchor = "target"` is used in a non-stealth in-repo project without an explicit bound target)?
6. **Line budgets & Mode 3 witnesses:** Report exact current line counts of every candidate file to edit (`< 600` cap) and list the exact unit/integration witnesses Mode 3 must pass.

Placement: this machine (local), the user named it.
