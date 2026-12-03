# NEON-WORKING-RULES-1

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Both installed working-rules routers resolve to the 1.0.14 role pages without growing the ordinary boot lane.

**Write.** `vibevm/vibepacks/org.vibevm.world/working-rules/v1.0.14/**`, `crates/vibe-cli/tests/wave1_neon.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test wave1_neon installed_role_paths -- --exact`

**Depends on.** none

**Read first.**
- `vibevm/vibepacks/org.vibevm.world/working-rules/v1.0.13/vibe.toml` — boot_snippet and conditional fragment
- `vibevm/vibepacks/org.vibevm.world/working-rules/v1.0.13/vibevm/vibespecs/boot/13-flow-working-rules.xml` — WHICH-PAGE-IS-YOURS and each role row
- `vibevm/vibepacks/org.vibevm.world/working-rules/v1.0.13/vibevm/vibespecs/boot/13a-planning-extension.xml` — COMPLETION-LIST-IS-THE-PLAN
- `vibevm/vibespecs/common/PROP-094-host-adoption-neon-and-accelerators.xml` — NEON-WORKING-RULES-1014

**Spec.** <spec://org.vibevm.core/vibevm/common/PROP-094#NEON-WORKING-RULES-1014>. Status unchanged.

**Decisions already made.**
- Original manifest 26 lines, main fragment 20, conditional fragment 8. New integration target starts at 0. No new fragment, role, boot keyword or tier.
- At most 500 changed authored lines; unmodified release copies are not new prose. Rust files stay within 600 lines; `specmark::scope!`, verifying test edges, `#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-094#NEON-WORKING-RULES-1014")]` for gated domain code, no unwrap/expect in domain code, doctests on public lib items, `cargo fmt`, Clippy `-D warnings`. The lead regenerates specmap.json.

**Tests and steps.**
1. Copy the complete 1.0.13 slot to 1.0.14. In the copy change only `[package].version` and both stale `/1.0.12/rules/` literals to `/1.0.14/rules/`. Leave `installed:org.vibevm.world/multi-user-planning` and role table unchanged.
2. Add `installed_role_paths`; create the following consumer twice; in the second append the planning row below the working-rules row. Run `UserScratch::vibe()` with `--offline install --registry` and the absolute local catalogue, then inspect generated INDEX/assembled boot and materialized role files.
```toml
[project]
group="org.demo"
name="neon"
version="1.0.0"
[requires.packages]
"flow:org.vibevm.world/working-rules"="=1.0.14"
```
```toml
"flow:org.vibevm.world/multi-user-planning"="=1.0.13"
```
3. Assert the main router and installed protocol.md, decomposing.md, lead-bounded.md and worker.md resolve in both; only planning-on includes the active extension and its with-multi-user-planning.md URL. Compare both fragment byte strings to the old fragments after the version substitution; reject extra unconditional bytes. Neither assembled boot loads Neon cards. Match the entire live old slot (file names and bytes) against tree `8f9c45cb6a79bc8fd4a314d63260b032a123927c`. Fail before: exact working-rules coordinate absent.

**Not in this entry.** No Neon instructions in boot; no host enrollment.

Entries that write vibevm/vibepacks/org.vibevm.world/working-rules/v1.0.14/vibe.toml run one after another.
