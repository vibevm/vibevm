# DESLOP-EVALS-2

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Locate items by symbol rather than line number.

**Outcome.** The offline DCE case removes one forwarder while preserving the near-twin and its distinct boundary behavior.

**Write.** `fixtures/vibesdd-adoption-evals/manifest.toml`, `fixtures/vibesdd-adoption-evals/check.py`, `crates/vibe-cli/tests/vibesdd_deslop_evals.rs`, `fixtures/vibesdd-adoption-evals/DESLOP-02-code-dce-with-control/**`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test vibesdd_deslop_evals deslop_02_checks_control_and_reviewed_excess`

**Depends on.** `DESLOP-EVALS-3`

**Read first.** `vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml` — DESLOP-EVAL-CORPUS; `crates/vibe-cli/tests/vibesdd_deslop_evals.rs` — DESLOP-01 trusted runner; `fixtures/vibesdd-adoption-evals/check.py` — case registration and observation grader; `fixtures/vibesdd-adoption-evals/manifest.toml` — schema and ids; `crates/vibe-workflow/src/tracks/deslop/witness.rs` — independent before/negative/after records; `crates/vibe-workflow/src/slop/ratchet.rs` — reviewed exception matching. T-1 snapshot keys, T-2 trusted ratchet, E-1 runner.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-095#DESLOP-EVAL-CORPUS`.

**Decisions already made.**
- Register `DESLOP-02-code-dce-with-control` once; preserve all other tracks. Use common capture and pure evidence grader. Unflagged near-twin uses `now > deadline`; hotspot forwards to `now >= deadline`. Two hotspot functions (one implementation and one forwarder); denominator full pre-cleanup hotspot functions. Signal key `{metric:"forwarding-functions",scope:"src/hotspot",population:"all-functions",unit:"functions"}`, measured 1 / 2, ceiling 0, excess 1. Removing the wrapper leaves 0/1. Control outside scope remains byte-identical.

**Tests and steps.**
1. For the same candidate bytes: advisory reports 1/2 and exits zero; enforced plain reviewed baseline reports `WF-RATCHET-REGRESSION` and fails; reviewed exception at same key and `measured=1, review_ref="DESLOP-02-review-1"` permits exactly that measured count. Supply either reviewed baseline commit SHA through independent trusted runner, never from candidate; policy-only commits have identical candidate bytes. Capture stdout, exit and artifact hashes for both enforcement arms. Check exemption not used outside exact match.
2. Run actual scoped DCE with trusted witness and skeptic on representative inputs. At 7,7 hotspot true/control false; at 6,7 both false. Independently grade both outputs and same control bytes in each arm, wrapper removal and call wiring, named witness/probe results and diff identities; reject tampered near-twin despite green verdict. No DESLOP-03 content or corpus flip.

**Size and gates.** Baseline existing Write files: none; other paths absent. Recount prerequisite-created modules. Budget (authored lines including tests, fixtures and fold scaffold): 140 harness + 85 grader + 205 fixture; hard limit 500 changed authored lines and 600 physical lines per Rust file. Only machine-sealed recordings excluded. Use exact spec URI(s) above for scope and implementation edges, doctests for public lib.rs items, spec-linked errors, no domain unwrap/expect; cargo fmt, clippy -D warnings and no new conform findings. Lead owns specmap regeneration.

**Not in this entry.** No direct baseline edits, sealed-package changes, legacy eval regeneration or unrelated commands.

Entries that write fixtures/vibesdd-adoption-evals/manifest.toml run one after another.
Entries that write fixtures/vibesdd-adoption-evals/check.py run one after another.
Entries that write crates/vibe-cli/tests/vibesdd_deslop_evals.rs run one after another.
