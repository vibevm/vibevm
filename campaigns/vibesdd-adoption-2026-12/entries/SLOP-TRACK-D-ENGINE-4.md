# SLOP-TRACK-D-ENGINE-4

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Locate items by symbol rather than line number.

**Outcome.** A pinned fold preserves local obligations and distinguishes actual registry comparisons from refusals.

**Write.** `crates/vibe-workflow/src/tracks/deslop.rs`, `crates/vibe-workflow/src/tracks/deslop/fold.rs`, `crates/vibe-cli/src/commands/workflow/deslop.rs`, `crates/vibe-cli/src/commands/workflow/mod.rs`, `crates/vibe-cli/tests/workflow_deslop_fold.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test workflow_deslop_fold deslop_fold_inventory_and_offline_compat`

**Depends on.** `SLOP-TRACK-D-ENGINE-2`, `SLOP-TRACK-D-ENGINE-3`

**Read first.** `vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml` — SLOP-BEHAVIORAL-WITNESS-AND-FOLD; `crates/vibe-requirements/src/change/fold/effect.rs` — Working::apply, Retext and remove; `crates/vibe-publish/src/compat/compare.rs` — compare, AnchorRow and CompatReport::errors; `crates/vibe-requirements/src/change/fold/plan.rs` — plan_fold and FoldEvaluation; `crates/vibe-workflow/src/gates.rs` — architectural approval and detached binding; `crates/vibe-workflow/src/tracks/deslop/witness.rs` — check_witness; `crates/vibe-workflow/src/tracks/deslop/skeptic.rs` — verify_skeptic. `registry_check_compat.rs::offline_compat_exit_and_wire`.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-BEHAVIORAL-WITNESS-AND-FOLD`.

**Decisions already made.**
- Keep fold and cleanup diffs separate. Reuse D-1 held native fold plus `plan_fold`, `FoldEvaluation`, and local inventory. Same-URI Retext for prose; inline fact requires pinned enclosing-section operation preserving all siblings. Stop on fold-would-reformat or inline retirement without address-preserving migration. Pinned remove records reason, leaves spec/void and live `heir` for a merge; no fabricated heir on genuine retirement or inheritance by children. Explicitly migrate `#[spec]` and `scope!` edges, or record justified retirement. No change to kernel or compatibility protocol.

**Tests and steps.**
1. Add comparison adapter accepting actual offline process capture. Drive built binary `registry check-compat --path candidate --against prior --json` using disposable releases `org.acme/auth@1.1.0` and `@1.0.0` as in `registry_check_compat.rs::offline_compat_exit_and_wire`. Validate shape, protocol `vibe-anchor-compat/1`, identities and classes. Real removed section: exit 1 with `removed-without-tombstone` report = completed breaking. Real missing prior: exit 1, empty stdout, refusal diagnostic = refused. Project-only and first release = unavailable, no invented attempt. Never equate exit 1 with a comparison, never follow heir from AnchorRow.
2. Assert local section, inline fact, sibling and incoming-edge inventory independent of all four results, `external_consumers=unknown` throughout. Exercise same-address rewrite, live-heir merge and honest retirement in held fixture. Verify both raw diff digests and expected section/edge bytes; actual `change review <id> --against <ref> --with-coverage` then `change apply <id> --plan-only`; inspect operation outcomes, remaining edges and untouched coverage (no map/unobserved is not verified). Do not apply to live root. No fact flip in this planning atom.

3. Before staging any Track D operation validate every resulting fact in the projected fold with `progress-core`: `FactStatus::parse`, `ArtifactRequirements::parse_csv` with exact canonical spelling/order on live facts, and `resolve_terminal`. Compare by address, not just parsed status: under `PROP-043#TERMINAL-FOLD-LAW`, same-URI `Retext` and enclosing-section edits preserve `status`, `requires`, `audience`, `action`, `actionstage`, `ref` (including absence) on prose-only survivors and untouched siblings. Exercise each attribute with a legal fixture. The preserved edit passes; deleting only `requires` from either target or sibling refuses before staging. For `retire-zombie`, `merge-duplicate` and `tautology-drop`, require `status="spec/void"` with the attribute `requires` absent (`PROP-043#REQUIRES-ABSENCE`); assert refusal even for `requires=""`, and success on correction with canonical `requires` unchanged on the live heir. A selected `demote-to-design` retaining a non-code norm passes only with `requires="decision"` or `requires="specification"`, not the old code requirement. Recheck the same rules on actual pinned material before apply.

**Size and gates.** Baseline existing Write files: none; other paths absent. Recount prerequisite-created modules. Budget (authored lines including tests, fixtures and fold scaffold): 210 adapter/inventory + 245 integration; hard limit 500 changed authored lines and 600 physical lines per Rust file. Only machine-sealed recordings excluded. Use exact spec URI(s) above for scope and implementation edges, doctests for public lib.rs items, spec-linked errors, no domain unwrap/expect; cargo fmt, clippy -D warnings and no new conform findings. Lead owns specmap regeneration.

**Not in this entry.** No direct baseline edits, sealed-package changes, legacy eval regeneration or unrelated commands.

Entries that write crates/vibe-workflow/src/tracks/deslop.rs run one after another.
Entries that write crates/vibe-workflow/src/tracks/deslop/fold.rs run one after another.
Entries that write crates/vibe-cli/src/commands/workflow/deslop.rs run one after another.
Entries that write crates/vibe-cli/src/commands/workflow/mod.rs run one after another.
Entries that write crates/vibe-cli/tests/workflow_deslop_fold.rs run one after another.
