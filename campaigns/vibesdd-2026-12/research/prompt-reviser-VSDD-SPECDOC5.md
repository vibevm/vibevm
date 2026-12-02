##subagent-quiet-clause

ROLE: entry reviser (Stage G — Milestone `VSDD-SPECDOC5`).

Your instruction is the brief file `/data/git/vibevm/campaigns/vibesdd-2026-12/research/REVISER-BRIEF.md`; read it first and follow every rule literally.

STRICT LOCKS:
- Write ONLY `/data/git/vibevm/campaigns/vibesdd-2026-12/entries/VSDD-SPECDOC5-*.md`, `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-SPECDOC5.entries.json`, and dispositions in `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-SPECDOC5.skeptic.md`.
- Do NOT edit Rust code, PROPs, or `plan.toml`. Do NOT run cargo or git write commands.
- Read code and specs EXCLUSIVELY from `/data/git/vibevm` (`017ef2917` + reconciled `PROP-*`), NEVER from your older worktree.
- Do NOT spawn subagents, do NOT use the network, do NOT read `PROP-055`.

Problem list to resolve (all 16 findings, verifying each in live code; Evidence Quorum required for any `rejected`):
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-SPECDOC5.skeptic.md`

Lead decisions to apply in addition (recorded in `research/DECISIONS.md`):
1. **Representability & `#` escaping (`GRAMMAR-2`, `GRAMMAR-5`, `CONVERSION-1`):** Extend reversible `\`-escaping in `specdoc/5` ordinary body paragraphs to lines starting with `#` as well as `@status:`, `@relates:`, and `\@` (fenced blocks literal). For legacy XML IDs containing spaces or any construct that diverges on round-trip, `convert_xml`/`classify_projection` fails closed with `IrDivergent` / `unsupported-target-format` (never silent corruption).
2. **Native XML stays authoritative in `vibe-facts` (`GRAMMAR-2`, `READERS-1`):** Read native `.xml` files directly from their parsed `SpecDoc` (preventing duplicate rows in `scan.rs:380–409` and preventing any projection discrepancy from mutating XML observations) and read native `.md` files from `specdoc/5` `from_markdown`.
3. **Extra-metadata point-status blank line (`GRAMMAR-3`, `GRAMMAR-6`):** Preserve the existing two-LF blank line for unchanged point-only status elements (`convert_tests.rs:78–85`), re-spelling only the two narrow shorthand forms (`@status:stage/state` and `@status:stage/state ref="..."`).
4. Respect all other skeptic catches (`READERS-2`/`4` declared-source selection, `READERS-5` fence delimiter width, `CONVERSION-3` pointing to `mdspec.rs`, `GRAMMAR-1` downstream compile gate, `SLOTS-FOLD-1`/`4` stronger checks, and exact `impl/done` placement!).

Save as you go: update entry files, `research/VSDD-SPECDOC5.entries.json`, and mark every line in `research/VSDD-SPECDOC5.skeptic.md` `[x] fixed: ...` or `[x] rejected: <reason + evidence>`.
Finish with `worker_done` (at most 15 lines): fixed/rejected counts by kind; entries split/added; any open questions.
Placement: this machine (local), the user named it.
