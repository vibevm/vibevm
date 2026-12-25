---
name: openspec-to-vibesdd
description: "[Transition] Graduate a reviewed OpenSpec capability to its native writer."
---

Use only on an explicit graduation request. This destination-owned entry in `org.vibevm.sdd/vibesdd@=1.0.16` accepts vanilla and attached OpenSpec (`org.vibevm.sdd/openspec`, `org.vibevm.sdd/vibeopenspec`) directly. Neither attach nor detach is a prerequisite. Older locks without this entry stay as they are: obtain the exact provider outside the target or report that it is unavailable. Installing or projecting a skill is not enrollment or consent.

### Preview before installation

From the pinned provider's `skills/openspec-to-vibesdd` directory, with Python 3.11+ and a trusted local Vibe executable, run:

```sh
python3 -B references/graduation.py preview --source "$original_project" --destination "$native_project" --vibe-bin "$vibe_executable"
```

Both paths are project roots (the source contains `openspec/`). For a vanilla checkout without a separate destination, give its path twice. This reads the original baseline, not a proposed future state. For each capability show all member ranges, revision and file hashes, mapped native addresses, occupied targets, previous change IDs and the writer before and after the proposed decision. Unmapped members have no approved target. Read the actual clauses and expected outcomes with the owner. Inventory each qualified open change, task and delta; archive entries are provenance, never approvals. Do not select, archive or replay proposals. A change with no known capability scope is a potential conflict for every capability.

### Select and fold one normative member at a time

Only use a destination with a committed manifest and lock, a qualified `org.vibevm.sdd/vibesdd` dependency, an installed `.` domain explicitly selecting `vibesdd`, and a separate committed canonical target baseline (`.md` or `.xml`). Never initialize on behalf of the owner, switch the selector, edit the live document or overwrite `bootstrap/principles.xml`. Track F reads a committed domain-relative mapping (`openspec/observations/import.json` here); do not create it in the original tree. If needed, separately authorize a distinct enrolled destination with committed source snapshots and mapping. Bind it to the original path, revision, locator and content; never promote from a copy whose original cannot be reread. Missing enrollment, source, authority, mapping, target or canonical bytes means preview only.

Freeze the whole capability using the [review and ledger procedure](references/review.md). Before a new session run `lookup`. For an eligible row show the expected outcome, disposition, address, prior review and proposed change. Obtain explicit staging authorization. Follow the destination's `vibe-adopt` distinction: an authored norm uses the `vibe-workflow-driver` **import** card, not empirical adoption. Sign the current native preview selection with the exact returned rationale and use its creation key. Start with `--track import --storage private --control-level strict`. Stage only the issued operation and payload, record its change ID, and review the exact effect digest. Nothing at this point transfers authority.

At the owner gate require the owner's detached decision on that digest. Recheck the original, writer map, conflict inventory, operation and destination before native review/check and `apply --plan-only`, then once more immediately before authorized native `apply`. A stale pin means stop; never refresh it silently. Verify the resulting postimage, acknowledge apply, run native `close` and acknowledge close. Require matching `Completed` evidence. The OpenSpec one-finalizer rule does not replace these native steps. Run `record` for the member only now.

### Change authority

Repeat for all selected normative rows. Hand each still-open conflict to a named native follow-up and accountable owner with the original qualified change ID, or resolve it upstream and obtain fresh review. Show the complete closure and disposition list for final acknowledgement. Only on that acknowledgement run `cutover`. The destination ledger records the new writer for this capability only. Partial work, rework, drift or ambiguity leaves the writer upstream. The tool does not lock the standalone OpenSpec writer: later edits mean divergence for review, not another automatic import. Other capabilities and their changes stay upstream. Detaching enhanced tools does not undo native decisions.

Review a lossless transfer map: pair every source normative unit with its destination address or an explicit removal and reason. Preserve scenarios and literal values; stop on any silent omission or condensation. Keep external mappings outside the repository.
