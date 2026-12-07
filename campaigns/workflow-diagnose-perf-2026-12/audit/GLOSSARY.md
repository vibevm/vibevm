# Glossary — `workflow-diagnose-perf-2026-12`

Each term is settled with a concrete case so Mode 2 specifications, tasks, and tests use identical meanings.

## Nested Git worktree / sub-repository vs monorepo domain
- **Case:** `/data/git/vibevm/.claude/worktrees/agent-a.../` contains a `.git` file (`gitdir: ...`) and a full checkout of `vibe.toml` and `Cargo.toml`. By contrast, `crates/vibe-core/` or `external/openspec/` has no `.git` entry inside it.
- **Distinction:** A non-root directory whose direct children include `.git` (regular file = linked Git worktree/submodule; directory = standalone nested clone) is an **isolated Git tree**, not an authored subdirectory of the selected consumer. Skipping non-root directories containing `.git` excludes agent worktrees and scratch clones without affecting any monorepo domain subdirectory (`observed`: 0 existing tests put `.git` in a nested domain).

## Exclusion parity (`diagnose::ignored` vs `slop::excluded`)
- **Case:** A consumer tree has `.claude/skills/vibesdd-change/SKILL.md` (or `.claude/worktrees/...`, `.agents/`, `.opencode/`, `.qwen/`, `generated/`, `boot/`).
- **Current contradiction (`observed`):** `diagnose.rs::ignored()` skips 6 names (`.git`, `.vibe`, `target`, `node_modules`, `vibedeps`, `vibepacks`), whereas `slop/mod.rs::excluded()` skips 12 names (those 6 plus `generated`, `boot`, `.agents`, `.claude`, `.opencode`, `.qwen`). Meanwhile `diagnose.rs::installed()` probes `.agents/skills`, `.claude/skills`, `.opencode/skills`, `.qwen/skills` **directly via `project.dir_if_present`**, never through `Tree::walk`.
- **Settled meaning:** `Tree::walk` directory exclusion governs **domain & witness discovery** (not direct skill verification in `installed()`). Excluding agent tool/worktree directories (`.claude`, `.agents`, `.opencode`, `.qwen`, `.worktrees`, `.zcode`) from `Tree::walk` preserves `installed()` skill verification, `.cursor/rules/` (`L3`), and `.github/copilot-instructions.md` (`L3`), while preventing agent worktrees/caches from spawning phantom domains or `WF-UNSAFE-PATH` slop errors.

## Streamed `slop` digest
- **Case:** `slop/mod.rs:221` hashes `Files = BTreeMap<String, String>` via `sha256_bytes(&serde_json::to_vec(&files)?)`.
- **Settled meaning:** Streaming via `serde_json::to_writer(&mut sha256_writer, &files)` produces the **exact same SHA-256 hex digest** byte-for-byte with zero intermediate `Vec<u8>` allocation.

## In-process Git blob verification
- **Case:** `evidence.rs:126-128, 201` verifies that working-tree bytes read via `vibe-safefs` equal the committed Git blob object recorded in `git ls-tree -r -t -z <rev>`.
- **Settled meaning:** Checking that `ls-tree` reports object type `"blob"` and regular file mode (`0o100644 | 0o100755`), then computing `SHA-1("blob <len>\0" || bytes)` (for 40-hex OIDs, via existing direct dep `ring::digest::SHA1_FOR_LEGACY_USE_ONLY`) or `SHA-256("blob <len>\0" || bytes)` (for 64-hex OIDs, via existing direct dep `sha2::Sha256`) and comparing against the `ls-tree` OID. Rejects symlinks (`120000`), trees (`040000`), gitlinks (`160000`), and any unknown OID length fail-closed.
