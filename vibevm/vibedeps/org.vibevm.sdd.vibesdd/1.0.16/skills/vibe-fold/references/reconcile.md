# Native review and fold

## Review

Fix the source revision and retained change ID. Read its acceptance document. Get REF from the actual integration target, not a branch-name convention. Substitute the project's real requirement scope in the last command.

```
vibe change review ID --with-coverage
vibe coverage --change ID
vibe select --where 'kind:req scope:spec://org.fixture/demo/common/ lacks:verifies'
```

Compare both coverage reports by address. A missing verifier and a linked verifier with no observed run are different objections. The selection finds graph gaps in its scope: it neither runs tests nor defines the denominator for this change. Record the witness symbol, run ID, outcome and tested revision when observed; otherwise say which evidence is missing.

```
vibe change review ID --against REF --with-coverage
vibe change fold ID --plan-only
```

Record the replay's target_ref and target_oid alongside the source revision. For each operation keep its ID, address, original pin, intended result and diff. Inspect each disposition, diagnostic and would_drop entry even when review exits zero. Compare the diff to acceptance: ask an independent reviewer what happens on success, on refusal, to neighboring behavior and outside the requested change. Record their objections and evidence separately from standards/style findings. A missing behavioral witness remains an objection even when style passes. State when independent review is unavailable; do not certify your own work in its place. Neither replay nor a clean review authorizes a write.

**Phantom completion and anchor hygiene:** A completed work item (`- [x]`) whose cited file, symbol or run is missing is a phantom-completion objection. Run the read-only [hygiene check](../scripts/hygiene_check.py) (`python3 -IB scripts/hygiene_check.py --task-refs --anchors ROOT SOURCE ...`) against retained change documents and work lists; report every `phantom completion` or `missing anchor` finding verbatim as an objection without issuing a collective verdict.

**Conditional ripple check:** Only when the change touches a public signature, default value, schema or wire format, lock contract or permission boundary, inspect downstream callers and dependents for breakage. Otherwise skip the ripple check without boilerplate.

## Reconcile

**Pre-fold intent reconciliation (detect-and-stop):** If the reviewed diff, replay or behavioral witness diverges from retained intent or acceptance, stop before pinning or folding. Never mutate baseline units directly (`PROTOCOL.xml` `ZERO-BYPASS`). Route back to `vibe-change` (`Update`) to amend the retained intent, acceptance and delta payloads under the same change ID, then return for a fresh review, coverage check, replay and plan before requesting apply authority.

On stale-base, preserve the original pin and proposal for **every** stale row. Compare each pinned intent with the actual target and re-author the payload on that baseline; inspect the resulting diff. For replace, match each live direct child by key (ID if no key), then recurse on each retained pair. A missing child needs an explicit same-change remove targeting it; naming an heir does not remove a child. Stop for unresolved refusals or dropped children and show their addresses.

Refresh rewrites the entire delta's pins, including siblings. Do not refresh until every stale row is reconciled, all child removals are accounted for, and authority for the revised proposal is restored. Only then run `vibe change pin ID --refresh`, followed by `vibe change check ID` and `vibe change check --against REF ID`. Repeat review, coverage, replay and plan on the fixed revisions. Never bypass pinning. For a fresh, accepted plan, explicit apply authority permits **one** baseline write:

```
vibe change fold ID
```

Fold does not close the change. Verify the baseline and refresh the specmap when configured before carrying out the approved close. If authority covered only the fold, stop before closing.

## Recover after response loss

Do not resend the missing request or start a replacement change. Before any mutation, resolve the same retained ID, compare the current revision, retained delta and original pins with the reviewed identities, and inspect its native change.toml and closure.toml (if present). Read the baseline at each touched address and the untouched neighbors. Compare the bytes and result digests with the accepted diff. For a still-open ID, read:

```
vibe change show ID
vibe change fold ID --plan-only
```

- **Open, all already-applied:** Require exactly the expected rows and matching bytes, with no refusal, dropped child or closure record. Report applied from those observations. Do not fold again. Check the baseline and refresh the specmap if configured; without close authority stop here. With it run the command below once, then reread the record and confirm the post-apply baseline bytes did not change.
- **Matching recorded close:** Match closure.toml to this ID, delta identity and each operation's ID, address, base and result. Report recorded closure without another close or apply. Distinguish the historical result from the state of the baseline now.
- **Mixed, stale, missing or ambiguous:** Show the row dispositions, missing records or conflicting bytes and stop for reconciliation. No mutation. A missing open directory, a lost response and a successful review are not evidence of closure.

```
vibe change close ID
```

Report three separate observations: **reviewed** (revision, target OID and objections), **applied** (per-row result and baseline evidence), **closed** (matching retained record). Mark any unsupported observation unknown.
