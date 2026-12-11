# Choosing the change route

For a new document and an addressable fact, use a spec-wrapped XML unit rather than plain `--body` text:
```sh
doc=spec://org.example/consumer/common/receipts
vibe change op add-doc --change receipts --target "$doc" --title Receipts --pin
printf '%s\n' '<spec xmlns="https://vibevm.org/spec/1"><issue title="Issue"><p><FACT-ID fact="true" status="impl/done" requires="implementation,verification">Issue one receipt per order.</FACT-ID></p></issue></spec>' > issue.xml
vibe change op add --change receipts --target "$doc#issue" --parent "$doc" --payload-file issue.xml --pin
```

## Explore

“Can I still cancel after dispatch?” is a question about today. Stay in the checkout. Do not allocate a change, question, plan or workflow session, or consult anyone's private planning context. Trace the actual caller, the unit in force and the named witness **before** asking the owner. For example, read the queue caller `src/queue.rs::cancel`, then the addressed unit and its witness `tests/cancel.rs::cancel_before_dispatch`:

```
vibe units --space baseline --address-prefix spec://org.example/consumer/common/queue#CANCEL
```

**Lookup:** the caller can cancel a queued request before dispatch. On success it records cancellation and stops retrying. Dispatch first makes cancellation too late; the caller leaves the request running and handles refusal rather than retrying. **Unresolved evidence:** `cancel_before_dispatch` exercises only the first ordering. Say which ordering wasn't witnessed; don't present it as a tested guarantee.

**Policy, only if a change is wanted:** put dispatch, then cancel, then acknowledgement on one timeline. Keeping dispatch as the cutoff refuses this cancel and leaves the request running. Moving the cutoff to acknowledgement accepts it, records cancellation once, and makes a retry return that state; after acknowledgement the caller must handle refusal. **Recommendation:** keep the existing cutoff unless the caller needs to withdraw a dispatched but unacknowledged request. Advice and silence are not selections. Present only choices whose consequences can now be explained. Batch independent questions; defer a conditional question until its parent choice makes it relevant. Record a material unanswered dependency with `vibe change ask ID "What happens to a duplicate cancellation?"` only for an already allocated ID.

**Legacy rationale and undecided proposals:** If the rationale behind legacy behavior cannot be proved from code, commits or normative specs, park it as an open question; never fabricate a backstory. When a proposal is still undecided, present a concrete counter-argument alongside a do-nothing or `kill` option and leave the workspace without opening a change until the owner selects a direction.

Once selected, record this ordering and caller obligation through the change at the existing `#CANCEL` address, not in a separate glossary or directly in the baseline. If installed, the `org.vibevm.sdd/bounded` cards `neon-audit` and `neon-decompose` offer an evidence review and an optional caller-boundary review. Neither is required here.

A spike needs separate, explicit authorization: agree on a time limit, one prediction (for example, two cancels produce one transition), a scratch-only write area and cleanup. Stop at the limit, remove the scratch code, and retain only the observation and its limitations. It is not an implementation pass. No prototype in Neon Mode 1.

## Start

Start a fresh, agreed intent directly; no questionnaire or spike by default. Local example:

```
vibe change new --title "Limit retries"
```

For a bound start, cite every installed origin by document address, not a package coordinate:

```
vibe change new --title "Limit retries" --from spec://org.acme/payments/common/limits#CAP --from spec://org.acme/audit/common/events#LOG
```

Keep the returned ID. Write intent (cap retries to prevent duplicate receipts) and acceptance (a fourth attempt is refused without a receipt) before drafting delta or work. If the reset event is genuinely unresolved, ask it against that ID and wait before drafting any dependent row. For an agreed new local unit:

```
vibe change op add --change ID --target spec://org.fixture/demo/principles#CAP --parent spec://org.fixture/demo/principles --title Cap --kind req --key Cap --body "Refuse a fourth attempt." --pin
vibe change check ID
```

For a new document, stage its creation first, then its first unit in the same delta. Substitute the actual addresses and requirement. The parent is the document address with no fragment (not `#root`). Never run `vibe spec new` or edit the baseline file.

```sh
vibe change op add-doc --change ID --target spec://GROUP/NAME/domain/doc --title "Title" --pin
vibe change op add --change ID --parent spec://GROUP/NAME/domain/doc --target spec://GROUP/NAME/domain/doc#UNIT --title Unit --kind req --key UNIT --body "Refuse a fourth attempt." --pin
```

When an active quickplan node is bound to this branch and task, record the returned outward change ID in that node. Never put private plan paths in the change.

Inspect each operation's freshness; a successful command alone is not evidence that every pin is fresh. Hand the retained ID to build, not to acceptance.

**Intent-Firewall:** When a mixed prompt combines spec or change authoring with out-of-scope implementation or operational tasks, partition it explicitly: perform only the in-scope spec or change edits and place every out-of-scope implementation or operational item under deferred `Next Actions`. Never execute out-of-scope code changes, migrations or operations while authoring a change.

**Prior ADRs, closed vocabulary and single-source anchors:** Before authoring intent or delta rows, check prior architecture decisions (ADRs and baseline principles) for conflicts or superseded rules. Keep closed-vocabulary terms (kinds, states, roles, dispositions) exact across intent, acceptance and payloads. Cite one canonical `spec://` anchor as the single source instead of duplicating normative wording across files.

## Update

### Preview

Use the supplied ID. Read its intent and acceptance at the declared document paths, its delta targets and payloads, retained work (including completion and its witness), and any recorded selections. Compare the current diff and the actual caller and witness to the requested wording:

```
vibe change show ID
vibe change review ID --against HEAD
```

Report only mismatches and proposed planning edits. If everything agrees, report no-op. If an artifact is missing, resume drafting at the first missing prerequisite (intent, then acceptance before delta or work). An unrelated intent belongs on the separate Start route.

Example mismatch: the retained retext row for `spec://org.example/consumer/common/queue#CANCEL` promises “Cancel before dispatch.” The proposed promise is “Cancel before acknowledgement.” Completed work cites `cancel_before_dispatch`, which passes under both promises. It cannot witness dispatch → cancel → acknowledgement. Name the row by its actual operation ID and target, and name that inadequate witness before seeking approval. Propose editing intent, acceptance and this row's payload only. Flag the old cutoff selection and completion evidence for renewed review, without changing either record.

### Approved wording edit

Only after approval for this cutoff, replace the superseded promise in the retained intent, acceptance and existing change-local payload at the path recorded by the row. Preserve unrelated text and the operation ID, target and base pin. For this example the three replacements are:

- Intent: Cancel before acknowledgement. A dispatched request remains withdrawable until acknowledged.
- Acceptance: Cancel before acknowledgement. Dispatch then cancel then acknowledge records cancellation once; retry returns cancelled. Acknowledgement first refuses cancellation and leaves state unchanged.
- Payload: Cancel before acknowledgement. Accept a dispatched but unacknowledged request once; refuse after acknowledgement.

```
vibe change check ID
vibe change review ID --against HEAD
```

Confirm the retained row is fresh and applicable and its candidate text expresses the new cutoff. A stale base or changed selection needs a decision; do not silently repin, rewrite frozen selections or mark work complete. `change op` appends: use it only for a genuinely new row, never to replace one. Stop on structural replacement unless there is an authorized procedure. Leave baseline and implementation untouched.
