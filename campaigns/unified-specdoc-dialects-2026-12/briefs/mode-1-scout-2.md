##subagent-quiet-clause

# Mode 1 Scout 2 Brief — `vibe-dialect` SpecKit (`speckit/1.4`) Lowering & All Downstream Consumers (`vibe-facts`, `vibe-check`, `vibe-requirements`, `vibe-workspace`, `specmap`, `vibe-cli`)

**Role:** Mode 1 Read-Only Audit Scout 2 (`unified-specdoc-dialects-2026-12`)
**Pinned Base Revision:** `3c3fa7e559e5728e1fecd785eccb2898359d19cc`
**Output Report Path (ONLY file you may write):** `/data/git/vibevm/campaigns/unified-specdoc-dialects-2026-12/audit/raw/scout-2-speckit-and-consumers.md`

## Rules
- **Do NOT read** `vibevm/vibespecs/boot/**` (the 145k boot lane).
- **Read-only audit:** Do NOT edit any product file, do NOT run `cargo build` or `cargo test`, and do NOT create any git commit.
- Read `/data/git/vibevm/campaigns/unified-specdoc-dialects-2026-12/VISION.md`, then inspect the relevant Rust & spec files under:
  - `crates/vibe-dialect/src/speckit/**` (`mod.rs`, `lex.rs`, `rules.rs`, `spec.rs`, `body.rs`, `constitution.rs`, `tasks.rs`, `questions.rs`, `other.rs`, and tests)
  - `crates/vibe-facts/src/**` (especially `scan/**`, `sync.rs`, `registry.rs`)
  - `crates/vibe-check/src/checks/{lowered_mirror.rs,facts_sync.rs,boot_directory.rs}`
  - `crates/vibe-requirements/src/{coverage/**,change/**,process/**}`
  - `crates/vibe-workspace/src/{install/dialect_mirror.rs,where_ctx/**,tree/**}`
  - `crates/vibe-cli/src/commands/{dialect.rs,facts.rs,coverage.rs,where_cmd.rs,check.rs,change/**}`
  - `xtask/src/**` (how `cargo xtask specmap` resolves `spec://` anchors against lowered mirrors vs native specs!)
  - `vibevm/vibespecs/common/{PROP-046*,PROP-081*,PROP-083*}`

## Six Mandatory Audit Questions (Answer With Exact File:Line Citations & Line Counts)
1. **SpecKit 1.4 Lowering (`crates/vibe-dialect/src/speckit/**`):**
   - Trace how `constitution.md`, `specs/<NNN>-<slug>/spec.md` (`FR-NNN`, scenarios, `NEEDS CLARIFICATION` questions), `plan.md`, `tasks.md`, and `other.rs` (`research.md`, `data-model.md`, `quickstart.md`, `contracts/*.md`) are lexed and lowered today, and what `speckit/rules.rs` currently permits or rejects.
   - Where does SpecKit call `blocks::lower_blocks` vs custom line regexes (`body.rs`, `spec.rs`, `constitution.rs`, `other.rs`)? How should `{#id ...}`, `##FACT-ID` / `@fact:ID`, `@fact/code:ID`, `@status:...` / `@impl/done`, and `relates` lower inside SpecKit documents while keeping 100% backward compatibility with vanilla `- **FR-001**: ...` and `[NEEDS CLARIFICATION: ...]`?
2. **Lowered Mirror Serialization & Reverse Line Mapping (`dialect_mirror.rs`, `LOWERED.toml`, `where_ctx`):**
   - When `recipe.lower(&tree)` produces a `SpecDoc` containing nested `Fact`s (paragraph facts, list-item facts, `@fact/code:` fence facts), statuses, labels, and relations, does `vibe_dialect::render_tree` (`to_xml` + `LOWERED.toml` unit/origin table) serialize and deserialize every single one of those fields losslessly?
   - Does `LOWERED.toml` record line-range origins for `Fact` IDs inside lowered units so `vibe where` (`where_ctx/sources.rs`, `position.rs`) maps `spec://<coord>/<mount>/<doc>#<FACT_ID>` back to the exact authored Markdown file & line in both Project-anchored (`<vibe_root>/openspec/...`) and Target-anchored Overlay Stealth (`<target_worktree>/openspec/...`) modes? Check the exact code in `vibe-dialect/src/manifest.rs` & `recipe.rs` and `vibe-workspace/src/where_ctx/`!
3. **`specmark` / `specmap` & `vibe coverage` Resolution:**
   - How do `vibe coverage` (`crates/vibe-requirements/src/coverage/**`) and `cargo xtask specmap` discover valid `spec://<group>/<name>/<mount>/<doc>#<ANCHOR>` targets?
   - Do they read lowered mirrors (`vibevm/vibespecs/<mount>/*.xml` and `.vibe/mirrors/<checkout-key>/<mount>/*.xml`) or re-lower dialect sources on the fly? Verify whether `#<FACT_ID>` and `#<CUSTOM_SECTION_ID>` authored inside OpenSpec/SpecKit files will resolve automatically or require an update in `coverage` / `specmap`!
4. **`vibe-facts` & `FactsSyncCheck` (`PROP-046`):**
   - Trace `vibe_facts::scan` and `vibe_facts::sync::check` + `vibe facts sync` (`commands/facts.rs`) + `FactsSyncCheck` (`vibe-check/src/checks/facts_sync.rs`): how does `vibe-facts` scan spec files for facts and statuses today?
   - Does `vibe-facts` scan lowered dialect mirrors (`vibevm/vibespecs/<mount>` — or skip `LOWERED.toml` directories?), or authored dialect directories, or only native `vibespecs`? What happens if an OpenSpec/SpecKit project writes `@fact:AUTH-1 ... @status:impl/done` and runs `vibe check` or `vibe facts` (both in Normal mode and in Isolated / Overlay Stealth mode)?
5. **`vibe-check` & `vibe-requirements` Compatibility:**
   - Check `LoweredMirrorCheck`, `BootDirectoryCheck`, `read_dialect_changes`, `plan_dialect_fold`, `plan_dialect_pins`: will rich `SpecDoc` facts/statuses/attributes inside lowered dialect XML documents trigger any unexpected check errors or XML schema rejections?
6. **Candidate File Inventory & Physical Line Counts:**
   - Measure exact `wc -l` physical line counts for all candidate files across `speckit/**`, `vibe-dialect/{manifest,recipe}.rs`, `vibe-facts`, `vibe-check`, `vibe-requirements/src/coverage/**`, `vibe-workspace/src/where_ctx/**`, and `vibe-cli`, plus existing test counts and required Mode 3 witnesses.

Write the complete report to `/data/git/vibevm/campaigns/unified-specdoc-dialects-2026-12/audit/raw/scout-2-speckit-and-consumers.md` and report completion.
