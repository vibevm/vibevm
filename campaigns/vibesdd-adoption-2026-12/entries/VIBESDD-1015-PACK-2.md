# VIBESDD-1015-PACK-2

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** A second consumer can install six self-contained skills, including recipes for all five tracks, alongside the unchanged five-skill release.

**Write.** `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.15/**`, `crates/vibe-cli/tests/wave1_flow.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test wave1_flow two_release_skill_closures -- --exact && TERM=xterm-256color bash tools/cargo-test-ran.sh -p vibe-cli --test trial_vibesdd --test vibesdd_authoring_guide --test vibesdd_bootstrap_collision --test vibesdd_core_install --test vibesdd_custom_roles --test vibesdd_example_isolation --test vibesdd_package_surface --test vibesdd_project_adopt --test vibesdd_project_build --test vibesdd_project_change --test vibesdd_project_inspect --test vibesdd_project_review_fold --test vibesdd_protocol --test vibesdd_weak_dependency && TERM=xterm-256color bash tools/cargo-test-ran.sh -p vibe-cli --test vibesdd_lesson && bash tools/cargo-test-ran.sh -p vibe-cli --test vibesdd_eval_corpus all_twelve_recordings_pass_the_offline_grader -- --exact && python3 -I -B fixtures/vibesdd-evals/check.py`

**Depends on.** VIBESDD-1015-PACK-1

**Read first.**
- `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibe.toml` — seven tables before the skills: `[package]`, `[compatibility]`, `[requires.packages]`, `[recommends]`, `[boot_snippet]`, `[bootstrap]`, `[[process]]`
- `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/boot/00-flow-vibesdd.xml` — bounded router
- `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/skills/vibesdd-adopt/SKILL.md` — frontmatter and own references
- `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/flows/vibesdd/PROTOCOL.xml` — ZERO-BYPASS and process order
- `crates/vibe-cli/tests/vibesdd_package_surface.rs` — assert_router; check_links
- `crates/vibe-cli/tests/vibesdd_package/support.rs` — registry and init_package
- `vibevm/vibespecs/common/PROP-094-host-adoption-neon-and-accelerators.xml` — VIBESDD-1015-SURFACE

**Spec.** <spec://org.vibevm.core/vibevm/common/PROP-094#VIBESDD-1015-SURFACE>. Status unchanged.

**Decisions already made.**
- Source manifest 64 lines, boot snippet 1; new test and driver files 0. Preserve epoch 1, normal flow, UPL-1.0, minimum 1.0.14, exact git-practices =1.0.13, weak planning recommendation, registered process and create-only starter. Do not fork the workflow state machine. No host lock until PACK-3 seals the entire slot.
- At most 500 changed authored lines; byte-identical copies are not new prose. Keep Rust files within 600 lines; `specmark::scope!`, test verifies edges, `#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-094#VIBESDD-1015-SURFACE")]` on gated implementation, no unwrap/expect in domain code, doctests on public lib items, `cargo fmt`, Clippy `-D warnings`. The lead regenerates specmap.json.

**Tests and steps.**
1. Copy the complete 1.0.14 tree to 1.0.15; set `[package].version` in the copy. In 1.0.15 only, move all five unchanged skill payload directories to package-root `skills/` and point their declarations there (outside the specs conversion root in `vibe-workspace/src/vibedeps/derived.rs::is_spec_document`); put the sixth there too. No engine change or duplicate trees. Append this row unless that exact row is already there. Append `vibe-workflow-driver` after `vibesdd-adopt` in the one-line router; keep its five axes and size cap, no recipe text.
```toml
[[skill]]
name = "vibe-workflow-driver"
path = "skills/vibe-workflow-driver"
description = "Request the next evidence-bound workflow prompt."
include = ["SKILL.md", "references/**"]
```
2. Add driver `SKILL.md` with matching name/description frontmatter; link exactly `references/{bridge,upgrade,deslop,import,adopt}.md` (expand the five filenames) and `references/antigravity-claude-antislop.md`. For every track: require running verb/track support before state creation, delegate to the CLI bootstrap, return its prompt/pause or refusal, never infer capabilities from package semver.
3. Write five separate recipes with these track-specific evidence requirements. Bridge: inventory, gated mixed-version enrollment, pinned baseline fold. Upgrade: compositional update, guarded manifest migration, skill drift review. Deslop: observations, DCE/DSE/DTE behavioral witnesses, fresh skeptic and digest gate before deletion. Import: non-destructive external preview and staged pinned fold. Adopt: characterize observations separately, no norm without owner selection, then change/build/review/fold. Keep dormant recipes fully written now. In the Anti-Slop reference allow an Antigravity lead to send a bounded evidence packet to an owner-permitted external Claude Code worker, require independent cold review or explicit human review, never same-session certification; no launcher requirement.
   Include the DESIGN.md §1.11 PROP-043 classification table in **each** recipe before sealing, not just in the driver or behind a project-local link. Validate before staging or folding with `FactStatus::parse`, `ArtifactRequirements::parse_csv` and `resolve_terminal`. Canonical `ArtifactKind` order: `specification`, `implementation`, `verification`, `documentation`, `decision`, `research`, `plan`, `disposition`, `external`.

   | Source claim | Status and requirements |
   |---|---|
   | Code-backed behavior | Stage `spec/done`, `requires="implementation,verification"`; advance only on real edges and green witnesses. |
   | Self-carried non-code norm | `spec/done` with the matching single kind: `specification`, `decision`, `research`, `plan` or `disposition`; retain the intended `audience`. |
   | Documentation only | `doc/done` (self-carried), or `spec/done` with `requires="documentation"` and `audience`; classify every migrated live fact explicitly. |
   | Machine schema | `spec/done` with owner-selected `specification,implementation,verification`, `specification,external` (nonempty `ref`) or `specification`. |
   | Retirement or merge | `spec/void`, no `requires`; retain `heir` for a merge. Demotion retires the code claim or explicitly reclassifies it as `decision` or `specification`. |

   Do not emit `unclassified` migrated facts. Preserve `requires`, `audience`, `action`, `actionstage` and `ref` across folds; never attach `requires` to any `*/void` tombstone.
4. Add `two_release_skill_closures`. Using the same catalogue and two fresh temp consumers install `org.vibevm.world/vibesdd@=1.0.14` and `org.vibevm.world/vibesdd@=1.0.15`. Parse both locks by coordinate/version/content_hash, compare installed ordered manifest skills, load all declared SKILL.md and traverse every relative link in its own closure. Verify create-only bootstrap and copied process/method bytes match the 1.0.14 source. On supported project loader run skill installation and assert projected reference files, no unresolved references. Keep the old release test in a mixed consumer. Exercise 1.0.15 in BOTH mixed and `[project].spec_format = "xml"` consumers from that same full catalogue. In each, run real `skill install` for a supported loader: read the actual destination SKILL.md and each linked reference recursively there, compare raw bytes with declared source payloads, require no skipped requested projection, missing file or unresolved link. For each of the five projected recipe files in both formats, assert the classification rows and their status/requirements pairings, exact nine-kind order, fold-preservation fields, explicit classification of migrated live facts and prohibition on `requires` for `*/void`; a table present only in SKILL.md does not pass. Check the create-only bootstrap semantics and the installed registered process path in both formats. Include a raw loaderless guide at `bootstrap/workflow-driver.md` with the CLI entry from the consumer root; link it from the new root README. Open the installed guide via the materialized README in both formats and check its instructions; PACK-3 completes and executes them with the helper before sealing. Both releases must remain usable in the same run. Verify original PROP-091, PROP-092, the complete legacy package and all twelve recorded eval directories including run artifacts using a recursive working-tree comparison against `git ls-tree -r` and `git cat-file blob` at the planned SHA; include added/untracked names. Frozen tree OIDs: `fixtures/vibesdd-evals` = `20363d6926aed6bd2a90fdae86687f92fc9b8ee2`, old flow = `78c4f625d684d3bdefe8b29af505a263520095d5`. Do not re-bless outputs.
```text
vibesdd-change vibesdd-build vibesdd-review-fold vibesdd-inspect vibesdd-adopt
vibesdd-change vibesdd-build vibesdd-review-fold vibesdd-inspect vibesdd-adopt vibe-workflow-driver
bridge upgrade deslop import adopt
```

**Not in this entry.** No edits to the five old skills, old recordings or historical facts. Do not capture the host lock yet.

Entries that write vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.15/vibe.toml run one after another.
