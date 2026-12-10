# Intent

Bring manifest role parity, beginner-friendly interactive `vibe init` UX, and out-of-tree stealth project placement under one coherent, spec-anchored contract:

1. **Manifest `[project]` ↔ `[package]` parity (`PROP-024#MANIFEST-ROLES-ARE-EQUIPOTENT`):**
   - Both `[project]` and `[package]` accept the same metadata, process, and format fields (`process`, `kind`, `epoch`, `format`, `spec_format`, `materialization`, `license`, `description`, `title`, `homepage`, `keywords`, `authors`), accessed via role-blind `Manifest` helpers.
   - `vibe init` exposes all three distinct format axes (`--format normal|simple`, `--spec-format mixed|markdown|xml`, `--materialization copy|hardlink|in-place`) and writes `epoch = 1` + metadata on both roles without refusing `--license` / `--description` on `[project]`.
2. **Interactive prompt contextual help and custom-choice row (`PROP-067#question`):**
   - Interactive wizard prompts support inline `[F1]` / `Alt+?` / `Alt+H` (plus bare `?` on list choices) contextual help rendered in a wrapped bordered panel without conflicting with typing `?` inside free-text fields (`Description`, paths, etc.).
   - Bilingual EN/RU articles driven by `vibe.ui.language` explain examples, `<group>/<name>` / `spec://` references, the three format stages, pros/cons of Normal vs Stealth, and pros/cons of committing vs gitignoring `vibedeps/`.
   - License selection provides an inline editable first row (`Your own: <input>`) followed by `Proprietary`, `UPL-1.0`, `Apache-2.0`, `MIT`, `GPLv3`.
3. **Arbitrary-location stealth projects via `location.toml` and explicit CLI overrides (`PROP-074#STEALTH-OVERRIDE-BINDING`):**
   - `<settings>/project-overrides/<id>/` holds either `vibe.toml` directly (embedded slot) OR a declarative `location.toml` (`schema = 1`, `root = "<abs-path>"`) pointing to a VibeVM `[project]` anywhere on disk (cross-OS without OS symlinks, strict 1-hop, SafeFS no-follow + disjoint from target repo and `.git` common dir, fail-closed on ambiguity/chains).
   - Explicit `--source-dir <PATH>` and `--vibe-dir <PATH>` CLI overrides work across `vibe user override`, `vibe agent`, `vibe wt agent` (`vwt agent`), and `vibe init` (with `--dry-run --json` reporting both `target_dir` and `source_root`).
   - Interactive `vibe init` asks Normal vs Stealth (in any directory), detects CWD role with smart defaults for Stealth while letting the user override both source and vibe directories, collects stealth alias and optional `materialize-local`, and asks whether to commit materialized `vibedeps/` in Git (updating `.gitignore` and `[install] gitignore_deps = true` when opted out).
