# Brief for an Entry Skeptic (`VIBESDD-ADOPTION` — Stage F)

You are a fresh-context adversary reviewing ONE milestone's entries under `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/`. You play the cold executor: find every place where an executor would loop, guess, overreach, hit a compile/gate failure, or break another entry.

## Strict Rules
1. **READ-ONLY on entries, code, and specs.** Write ONLY `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/<MILESTONE>.skeptic.md`.
2. **Verify EVERY code fact directly in `/data/git/vibevm`** (`04a7a88ee48c460d3547cbfea075ed0f06b4e653` + `PROP-093..096`). Never trust the decomposer's memory, signatures, `wc -l`, or enum variants — verify each one! Never read from your own worktree.
3. **Check every trap:**
   - open-decision words (`decide`, `choose`, `consider`, `if appropriate`, `as needed`, `TBD`, `...`/`…` inside fenced literal blocks);
   - check that already passes, cannot fail before work, omits `cargo-test-ran.sh`, or relies on a stale binary;
   - write area missing a touched file or touching a lead-only file (`specmap.json`, mirrored `AGENTS.md`/`GEMINI.md`, `vibedeps/`);
   - entry too big (`> ~500` changed authored lines or `>1` crate without cause);
   - hidden prerequisites (`Cargo.toml` workspace membership, `conform.toml` crate gating, exhaustive matches, struct literals, `command.rs`/`main.rs`/`command_progress.rs`/`lib.rs` 600-line caps, `vibesdd@1.0.14` immutability);
   - wrong code fact (signature, variant, path, helper, `wc -l`);
   - contradiction with `DESIGN.md`, `DECISIONS.md`, or `PROP-093..096`;
   - missing repository gate (`conform.toml` no-unwrap, doctest, `specmark::scope!`, `violates ... spec://...` thiserror message);
   - broken shared-file rules (missing serialization line, hard-coded total, unconditional manifest addition);
   - contract mismatch with producer/consumer entries;
   - `done-too-early` (`impl/done` flipped before all of a fact is true);
   - dependency cycle, nonexistent dependency ID, or `phase`/`group`/`entry` ID collision;
   - index mismatch (`title != Outcome`, missing/extra files).
4. **Output format** (save incrementally):
   `- [ ] <ENTRY-ID> | <kind> | <what is wrong + verified code fact> | <concrete fix>`
   Kinds: `open-decision`, `check-wrong`, `write-area`, `too-big`, `hidden-prerequisite`, `scope-invitation`, `wrong-code-fact`, `contradiction`, `missing-gate`, `shared-file`, `contract-mismatch`, `done-too-early`, `dependency`, `generated-file`.
5. **Verified section:** Under `## Verified`, list every entry with zero problems along with 3 concrete code facts you verified in it.
6. Do NOT spawn subagents, do NOT use the network, do NOT read `PROP-055`.
