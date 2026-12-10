# Campaign Vision — `unified-specdoc-dialects-2026-12`

## Problem & Owner Mandate
Currently, OpenSpec (`openspec/2.2`) and SpecKit (`speckit/1.4`) files are parsed by custom minimal lexers in `crates/vibe-dialect` (`openspec/lex.rs`, `speckit/lex.rs`, and `blocks.rs`), where `blocks.rs` explicitly quarantines Vibe fact tokens (`Opaque::FactToken`) into inert `text` code fences instead of using VibeVM's own `vibe-specdoc` Markdown frontend (`progress-core` + `md_attrs`).

Because neither upstream OpenSpec CLI nor GitHub Spec Kit has conflicting syntax with VibeVM's Markdown directives (`##FACT` / `@fact:ID`, `@fact/code:ID`, `@status:...` / `@impl/done`, `{#id}`, `relates`, heading attributes), `vibe-dialect` can and should use our `vibe-specdoc` parser engine inside OpenSpec and SpecKit documents — turning OpenSpec and SpecKit into full-power VibeVM specification layouts while maintaining 100% backward compatibility with vanilla Markdown specs.

## Core Goals
1. **Unify block & sub-section lowering in `vibe-dialect` with `vibe-specdoc` / `progress-core`:**
   - Replace `Opaque::FactToken` quarantine with real VibeVM fact, code-fact, status, relation, and attribute lowering in both `openspec/2.2` and `speckit/1.4`.
   - Report malformed VibeVM directives via structured `vibe-dialect` diagnostics with exact source file and line offsets (never panic, never silently swallow broken `@fact` / `@status` / `{#id}`).
2. **100% Vanilla OpenSpec 2.2 & SpecKit 1.4 Backward Compatibility:**
   - Plain Markdown specs without VibeVM directives lower identically, keep deterministic digests, and pass all existing OpenSpec `pin` / `apply` (text patcher) / `close` / archive tombstone flows and SpecKit lowering flows.
   - Upstream OpenSpec `### Requirement: <Name>` delta matching (`ADDED` / `MODIFIED` / `REMOVED` / `RENAMED`) works seamlessly whether a requirement is vanilla or carries VibeVM facts/statuses/attributes.
3. **Full End-to-End Integration Across All VibeVM Consumers & Topologies:**
   - `specmark` / `cargo xtask specmap`, `vibe check` (`lowered_mirror`, `boot_directory`, `facts_sync`), `vibe coverage`, `vibe where`, `vibe facts`, and `vibe change` work seamlessly on VibeVM facts & anchors inside OpenSpec and SpecKit across Normal, Isolated Stealth (`anchor = "project"`), Overlay Stealth (`anchor = "target"`), and linked Git worktrees.
   - Verified empirically with unit/integration suites AND blind cold Antigravity subagents.
