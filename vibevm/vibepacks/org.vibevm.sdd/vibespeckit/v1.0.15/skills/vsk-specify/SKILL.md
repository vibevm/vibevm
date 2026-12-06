---
name: vsk-specify
description: Write a scoped feature spec and compare the intended behavior with what the pinned reader recognized.
---

Confirm the selected node, mount and exact feature directory. On an undecided proposal, surface counter-evidence alongside the claim and allow `kill` or `needs-clarification` before scaffolding; while undecided or killed, create zero files or directories under `specs/` (`PROP-083`). Agree on the caller, outcome and observable exceptions before editing its `spec.md`, parking any unprovable legacy rationale as an open question rather than asserting it as fact. Record the intended inventory from the author's meaning, not from a query. Keep existing language, IDs and layout unless the owner approves a change. Example for `org.example/counter`, mount `desk`, feature `pickup`:

```markdown
# Collect a parcel
### User Story 1 - Read a collection slip (Priority: P1)
A clerk scans a slip at the counter.
**Acceptance Scenarios**:
1. A known slip displays the matching shelf.
### Functional Requirements
- **FR-001**: The counter MUST return the shelf for a known slip. [references spec://org.example/counter/desk/constitution#Keep_slips_private]
- **NFR-001**: The lookup fits in the scanner's memory.
## Success Criteria
- **SC-001**: A clerk sees one shelf per successful scan.
## Critères de réussite
- **SC-002**: An empty scan has one outcome. [NEEDS CLARIFICATION: What should an empty scan display?]
```

Run `vibe dialect check --json` from the node and inspect diagnostics by source. Then run `vibe units --space change --address-prefix spec://org.example/counter/desk/pickup/ --json`, substituting the selected prefix (keep the final slash). Compare counts **and identities**; a sibling can also have FR-001. Record revision, full address, file and inclusive range for each match. For this spec, FR / US / SC / story-scenario counts are **1 / 1 / 2 / 1 intended**, **1 / 1 / 1 / 1 observed**. Expected observations in `specs/pickup/spec.md`:

| Full address | Lines |
| --- | --- |
| `spec://org.example/counter/desk/pickup/spec#FR-001` | 7–7 |
| `spec://org.example/counter/desk/pickup/spec#US1` | 2–5 |
| `spec://org.example/counter/desk/pickup/spec#SC-001` | 10–10 |
| `spec://org.example/counter/desk/pickup/spec#US1-AC1` | 5–5 |

Unmatched: line 8, `NFR-001`, is authored performance prose without a typed address. Lines 11–12, `Critères de réussite` and its bullet, do not produce the intended `spec://org.example/counter/desk/pickup/spec#SC-002`. Keep the excerpts and report the gap even if the command exits successfully. Do not rewrite these markers, translate a heading back, or count prose as a requirement to make the totals agree.
