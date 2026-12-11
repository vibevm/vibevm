# Single-repository delivery

## Check the lane before dispatch

Resolve `flow:org.vibevm.sdd/bounded` from the consumer's `vibe.lock`, not a registry or another checkout. Require one flow row for `org.vibevm.sdd/bounded@1.0.16`; match its installed manifest (kind, group, name and version) and content to the lock. Read the installed role cards below, relative to that slot:

```text
rules/decomposing.md
rules/neon-audit.md
rules/neon-decompose.md
rules/lead-bounded.md
rules/worker.md
```

If a card is missing or the slot is incompatible, do not delegate. Offer step-by-step `/vibe-change` → `/vibe-build` → `/vibe-fold`. If a contract crosses repository boundaries, recommend `/vibe-do-group` instead. For 3+ coupled domains or high-blast technical unknowns that static inspection cannot resolve, recommend `/vibe-do-big`. For a single repo, downshift to the direct lane only if at most two files change, no public API, wire format or schema changes, and no open product forks remain. Unknown size or scope does not qualify. Keep every `--pin` and the fold confirmation even in the fast lane.

## Entry Point A: new task

1. **Mode 1 — audit.** Run parallel read-only audits of the live caller, baseline and witnesses. Give a cold skeptic the evidence to challenge independently. Combine unresolved product choices into one owner question; no prototype or baseline edits.
2. **Owner Gate 1.** Present the proposed behavior, exclusions, decisions and acceptance examples. Wait for the owner's selection, then freeze `CONTRACT.md` at that revision. Stop on unresolved choices.
3. **Mode 2 — stage and decompose.** Run `vibe change new`, capture its ID, write intent and acceptance, then stage operations with `--pin`. For a new document use `vibe change op add-doc` before `vibe change op add` as in `/vibe-change`. Record the outward ID in the bound campaign node, if any. Decompose against the frozen revision into packets with disjoint writes, explicit reads, acceptance checks and dependencies.
4. **Gate F.** A fresh cold reviewer checks pins, coverage of the frozen contract, packet boundaries, prerequisites and tests before release. Correct objections and repeat with the revised packets; the author cannot approve their own decomposition.

## Entry Point B: existing change

Read the named or sole open change's intent, acceptance, retained work and delta. Skip Mode 1 and do not allocate another change. Run `vibe change check ID` and inspect every pin. Missing intent, stale pins or an amendment goes back to `/vibe-change`; never silently refresh. Verify or complete the revision-bound decomposition, then obtain the same fresh cold Gate F entry review before Mode 3.

## Delivery and closure (both entries)

**Mode 3.** Release ready packets only. Each worker receives only its revision-pinned packet and `worker.md`: no boot discovery, no private steward discovery and no authority to fold. Run the named tests and, when `specmap.toml` is present, `vibe specmap --check --with-change ID`. Keep actual revisions, results and any unrun checks. The lead reviews diffs and verifies the assembled change rather than accepting worker reports.

**Owner Gate 2.** Run the `/vibe-fold` preview. Show the delta, tests, coverage and unresolved objections; stop for explicit approval of that exact result before fold and close. A changed target or intent requires a fresh preview.
