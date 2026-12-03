# SLOP-TRACK-D-ENGINE-1

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Locate items by symbol rather than line number.

**Outcome.** Track D refuses to classify a destructive proposal until every disappearing obligation and verifier has a disposition.

**Write.** `crates/vibe-workflow/src/tracks/mod.rs`, `crates/vibe-workflow/src/tracks/deslop.rs`, `crates/vibe-workflow/src/tracks/deslop/cohort.rs`, `crates/vibe-workflow/src/frontier.rs`, `crates/vibe-workflow/src/tracks/deslop/material.rs`, `crates/vibe-cli/tests/workflow_cli.rs`, `crates/vibe-workflow/src/frontier/tests.rs`, `crates/vibe-cli/tests/workflow_deslop_cohort.rs`, `crates/vibe-workflow/src/frontier/recipe.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test workflow_deslop_cohort parent_removal_expands_live_losses_before_any_control_gate && bash tools/cargo-test-ran.sh -p vibe-workflow --lib frontier::tests::frontier_uses_observations_and_halts -- --exact && bash tools/cargo-test-ran.sh -p vibe-cli --test workflow_cli workflow_cli_contract -- --exact`

**Depends on.** `SLOP-TELEMETRY-RATCHET-2`, `WF-PORTABLE-STORE`, `WF-FRONTIER-ENGINE`, `VIBESDD-1015-PACK`, `HOST-WAVE1-BRIDGE`

**Read first.** `vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml` — SLOP-TRINITY-DCE-DSE-DTE; `crates/vibe-requirements/src/change/fold/effect.rs` — Working::apply and remove; `crates/vibe-requirements/src/change/fold_effect_cases.rs` — remove_turns_the_unit_and_its_children_into_tombstones; `crates/vibe-workflow/src/frontier.rs` — step dispatch; `crates/vibe-workflow/src/tracks/bridge.rs` — track registration pattern; `crates/vibe-workflow/src/portable.rs` — portable candidate sidecars. `fold/addresses.rs::index`; M1 `model.rs` and both activation tests.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-TRINITY-DCE-DSE-DTE`.

**Decisions already made.**
- `DeslopEffect` is the production schema-1 sidecar in M1's portable generation. Import `model::{OptimizationPass,CandidateDisposition}`; no new wire enums. Strict schema includes `step_id,base_revision,domain,write_area,members,author_attestation,fold,cleanup`; patches reference distinct immutable raw bytes by relative path and sha256. Each file row includes relative destination, preimage (or null), postimage (or null), content-addressed blobs; `members` maps URI or portable qualified symbol to pass, disposition, evidence refs, retained promise/successor + witness or retirement reason. Material loader pins selected consumer and base to the local session; load author principal/session from a locally protected issuance record bound to the held consumer, candidate and base (or independent signature); refuse destructive eligibility without it. Never authenticate author via a user-editable record; authenticate author via local session attestation, not a sidecar label. Reject alias, escape, symlink, unlisted file, duplicate, digest mismatch, missing or oversized blobs; cap 256 members, 4 MiB/material. Use M1 safe content store, not `work.toml`.

**Tests and steps.**
1. Register sealed deslop-semantic track. Through real `workflow start --track deslop --creation-key pilot` and `workflow next --session <returned-id> --ack <issued-step> --issued-generation <returned-generation> --evidence candidate.json` accept a typed ACK such as `{"schema":1,"kind":"deslop-candidate","material":"materials/candidate.json"}`. Resolve its references under the held store, never arbitrary host paths. Return M1 `outcome=repair-needed` with actual `session_id,step_id,missing_input` naming losses, or next classification prompt on complete accounting. Exercise a literal round trip, bad digest and missing blob with unchanged live files.
2. In disposable held images stage the real pinned change and run native `plan_fold`/`apply_fold` there, not against live sources. Keep raw before/after PROP-043 attributes keyed by address for the disposition checks; a missing `requires` must remain distinguishable from an empty attribute. Check applied bytes match the proposed fold; apply bounded cleanup material only against matching post-fold bytes. Walk all three held images, including addressable sections (live vs void), paragraph inline facts, qualified verifier definitions and actual local `#[spec]`/`scope!` edges. Diff consecutive inventories; never accept caller inventory, `affected_addresses` alone, or inherit parent heir. Classify expanded obligations *and removed verifiers* before dispatch at all three levels. Out-of-area loss defers, never widens scope.
3. Remove a real P with live A/B and an inline I under B; `fold/effect.rs::remove` clears blocks and recursively voids children. Delete `verify_b` in cleanup. Rows only for P/A → individually missing B, I, verify_b even under yolo. Add only B and prove still refused; authorize individual I migration preserving its address, and verifier replacement/retirement with evidence. If the parent removal would lose the inline address, use a corrected pinned operation preserving I instead; assert no false positive for a vanished obligation. Check live bytes unchanged and no inherited heirs. Update only deslop unsupported assertions in the M1 CLI contract and frontier unit test; upgrade/import/adopt still refuse before allocation. No destructive instruction yet.

**Size and gates.** Baseline existing Write files: none; other paths absent. Recount prerequisite-created modules. Budget (authored lines including tests, fixtures and fold scaffold): 300 material and inventory + 175 tests; hard limit 500 changed authored lines and 600 physical lines per Rust file. Only machine-sealed recordings excluded. Use exact spec URI(s) above for scope and implementation edges, doctests for public lib.rs items, spec-linked errors, no domain unwrap/expect; cargo fmt, clippy -D warnings and no new conform findings. Lead owns specmap regeneration.

**Not in this entry.** No direct baseline edits, sealed-package changes, legacy eval regeneration or unrelated commands.

Entries that write crates/vibe-workflow/src/tracks/mod.rs run one after another.
Entries that write crates/vibe-workflow/src/tracks/deslop.rs run one after another.
Entries that write crates/vibe-workflow/src/tracks/deslop/cohort.rs run one after another.
Entries that write crates/vibe-workflow/src/frontier.rs run one after another.
Entries that write crates/vibe-workflow/src/tracks/deslop/material.rs run one after another.
Entries that write crates/vibe-cli/tests/workflow_cli.rs run one after another.
Entries that write crates/vibe-workflow/src/frontier/tests.rs run one after another.
Entries that write crates/vibe-cli/tests/workflow_deslop_cohort.rs run one after another.
Entries that write crates/vibe-workflow/src/frontier/recipe.rs run one after another.
