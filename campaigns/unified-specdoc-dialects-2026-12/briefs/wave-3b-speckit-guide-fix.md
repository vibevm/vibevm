# Worker Packet — Wave 3b Fix (`USD-07`: SpecKit 1.4 Skill Guide Item Syntax & Executable Guide Example Test)

`##subagent-quiet-clause` — Do NOT run the full 145k session boot lane. Read ONLY this packet and the exact files named below.

## Pinned Baseline & Branch
- Worktree: `/data/orca/workspaces/vibevm/vibevm-builder-7`
- Branch: `usd/USD-07` checked out from `0d440d2fd` (`main`).

## Background (Found by Live Blind Antigravity Subagent Verification)
In SpecKit 1.4 (`crates/vibe-dialect/src/speckit/spec/scan.rs:27-29`), `FR_ITEM` and `SC_ITEM` match `^- \*\*(FR-[0-9]{3,})\*\*: (.+)$` and `^- \*\*(SC-[0-9]{3,})\*\*: (.+)$` — non-empty text MUST appear after `: ` on the bullet line itself (and `draft.lines[0]` receives that captured text so `Owner::read` consumes `@status:<stage>/<state>` cleanly when placed right after `: `).
Currently, `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15/skills/vibe-annotate-specs/references/speckit-1-4.md` lines 32-33 show:
```md
- **FR-001**:
  @status:spec/done
```
When our live blind subagent followed that example verbatim, `vibe dialect check` emitted `item-near-miss` on `- **FR-001**:` and `standalone status has no fact owner` on line 33! Writing `- **FR-001**: @status:spec/done` (with indented continuation paragraphs below it) satisfies `FR_ITEM`/`SC_ITEM` and `Owner::read` with zero warnings and zero errors.

## Exact Files Authorized to Read
1. `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15/skills/vibe-annotate-specs/SKILL.md`
2. `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15/skills/vibe-annotate-specs/references/speckit-1-4.md`
3. `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15/skills/vibe-annotate-specs/references/openspec-2-2.md`
4. `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15/skills/vibe-annotate-specs/references/native-markdown.md`
5. `crates/vibe-cli/tests/cli_spec_annotate_skill.rs`
6. `crates/vibe-cli/Cargo.toml`
7. `crates/vibe-dialect/src/speckit/spec/scan.rs`

## Authorized Write Area
- `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15/skills/vibe-annotate-specs/references/speckit-1-4.md`
- `crates/vibe-cli/tests/cli_spec_annotate_skill.rs` (`< 600` physical lines)

## Required Changes
1. **`references/speckit-1-4.md`:**
   - Update the **After** block so `- **FR-001**:` keeps `@status:spec/done` on the same line after `: ` (`- **FR-001**: @status:spec/done`), and include `**Acceptance Scenarios**:` + `1. **Given** an expired session, **When** a client requests profile data, **Then** the API returns HTTP 401.` in both **Before** and **After** so the excerpt is a self-contained zero-warning SpecKit 1.4 story + requirement + custom section.
   - Explicitly state in the trailing prose rule: for `- **FR-NNN**: <text>` and `- **SC-NNN**: <text>`, NEVER leave `- **FR-NNN**:` empty at end of line (which triggers SpecKit's item near-miss warning); put `@status:<stage>/<state>` (or the single-claim `@fact:` / requirement text) immediately after `: ` on the bullet line, and indent any subsequent `@relates:`, `@fact:`, `@fact/code:` and fenced code continuation lines by at least two spaces.
2. **`crates/vibe-cli/tests/cli_spec_annotate_skill.rs`:**
   - Add a test `guide_after_examples_pass_real_parsers_with_zero_diagnostics` that extracts the `**After**` Markdown snippet from `native-markdown.md`, `openspec-2-2.md` (prepending `# Sessions\n\n` if the excerpt starts at `## Purpose`), and `speckit-1-4.md` (prepending `# Feature Specification: Sessions\n\n## User Scenarios & Testing\n\n` under `specs/001-sessions/spec.md`), runs `vibe_specdoc::from_markdown` / `vibe_dialect::recipe("openspec", "2.2")` / `vibe_dialect::recipe("speckit", "1.4")` (or invokes `scratch.vibe()` `dialect check` / `facts check` in a temp project if `vibe-cli` integration tests don't link `vibe-specdoc` directly), and asserts **0 errors and 0 warnings** AND that the expected lowered fact IDs (`SESSION-IDLE-TIMEOUT`, `SESSION-EXPIRED-STATUS`, `SESSION-EXPIRED-BODY`, `SESSION-CLOCK`) exist!

## Mandatory Gates Before `worker_done`
1. `rustfmt --check --edition 2024 crates/vibe-cli/tests/cli_spec_annotate_skill.rs`
2. `crates/vibe-cli/tests/cli_spec_annotate_skill.rs` strictly `< 600` physical lines.
3. `TMPDIR=/tmp cargo test --locked -p vibe-cli --test cli_spec_annotate_skill --test trinity_w0b_packs` (100% PASS).
4. `TMPDIR=/tmp cargo run --locked -p xtask -- fs-guard check` (0 stale, 0 violations) and `TMPDIR=/tmp cargo run --locked -p xtask -- conform check` (0 new).
5. Commit cleanly on `usd/USD-07` (`fix(packs): keep SpecKit item status inline after FR/SC prefix in spec-annotate`), ZERO AI attribution, NO `git push`, and call `orca orchestration worker_done`.
