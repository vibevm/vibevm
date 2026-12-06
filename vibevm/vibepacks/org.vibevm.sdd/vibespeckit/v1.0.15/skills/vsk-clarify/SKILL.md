---
name: vsk-clarify
description: Resolve a decision in the selected feature and verify that the old open marker is gone.
---

Read the feature spec, its cited principles and the existing caller behavior first. Cite the file and range for facts already settled; do not ask the owner to supply them again. For pickup, the charter forbids showing a full code, but does not choose the empty-scan message. Ask only the question ready for a decision: **What should an empty scan display?** Default: “Scan a slip” immediately, with no lookup. Alternative: search the queue for the last parcel. With an empty scan after another clerk used the counter, the default prompts again; the alternative could reveal the other clerk's shelf. Defer how long to remember a parcel until someone actually chooses reuse.

Before authorization, report the choice without editing. Once authorized, replace `[NEEDS CLARIFICATION: What should an empty scan display?]` at its original line in the selected `spec.md` with the agreed behavior, for example “Display Scan a slip without a lookup.” If a decision history is wanted, record it there too:

```markdown
## Clarifications
- Q: What should an empty scan display? → A: Display Scan a slip without a lookup.
```

Re-read the feature and run `vibe dialect check`. An appended answer with the original marker still present yields **one open, one answered**. Replacing the marker and keeping the answer yields **zero open, one answered** for this example. Locate the decision by text and source range rather than a persistent question number. This edit does not by itself make SC-002 a typed criterion.

When resolving an open marker in place, atomically scrub any superseded or contradictory prose in the same spec so no stale alternative remains beside the settled decision.
