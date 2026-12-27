# Bind a group delivery

Resolve `flow:org.vibevm.sdd/bounded@1.0.16` in the consumer's `vibe.lock`. Match the installed manifest and content to the locked flow and load its protocol, templates and driver contract from that slot:

```text
rules/do-group.md
rules/do-group.templates.md
rules/do-group-topology.md
rules/do-group-flow.md
rules/routing/DRIVER-CONTRACT.md
```

For `routing=<driver-id>`, resolve the selected driver under the contract: an explicitly bound `<group>/<pkg>#<path>` in its locked installed package, or the built-in `rules/routing/<id>.md` in bounded. Do not accept an arbitrary executable or substitute a different transport. When routing is omitted, propose an available driver from the environment, identify where it will send packets, and obtain owner confirmation before contact. On a missing or incompatible binding, stop before dispatch.

## Entry Point A — new cross-repo wave

1. Identify the hub and all participants (N >= 2; support N >= 3 directly). On direct pairing, resolve the hub and choose `pair` or `star`; for the owner's own network, map it and check the invariants. Show the link table with the roster. Bind each repo, branch, revision, role, dialect and boundary to the same wave. Audit each checkout read-only. Collect conflicting expectations from every member into a single list for the hub owner.
2. At the unified product gate, obtain decisions and freeze the shared `CONTRACT.md` revision. In Mode 2 each native member runs `vibe change new`, records intent and acceptance, and pins its local delta (`vibe change op add-doc` for a new document, then `vibe change op add` for its first unit, each with `--pin`). A foreign member uses its own dialect. Bind every member's change identity and revision to the frozen contract.
3. Follow the locked protocol for packet review, member implementation, compatibility vectors and the joint end-to-end witness. Retain the tested revisions and outcomes for every participating boundary, not just the hub.

## Entry Point B — one-turn resume

Read the named `GROUP-STATE.toml`, validate its wave, contract revision, roster, driver and local change identities against the participating branches. Resume the first unfinished gate in this turn; do not open new changes or rerun a completed gate. Stop on drift or missing evidence. Record shareable identifiers and evidence only: zero private stewardship paths, credentials or private plan pointers in group state.

## Unified Owner Closure Gate

Gather read-only previews for all members, including `vibe change review ID --against REF --with-coverage` and `vibe change fold ID --plan-only` for native changes. Present the joint witness, exact revisions, diffs and gaps together; wait for explicit owner approval. For each approved native member fold once (`vibe change fold ID`), verify the result, refresh any configured specmap, then close (`vibe change close ID`). Foreign members use their approved dialect closure. Record each outcome separately: a partial or lost response is not group completion. Inspect the same member's state before resuming; never repeat a fold blindly.
