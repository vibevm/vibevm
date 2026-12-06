---
name: vsk-plan
description: Choose a feature design by walking a caller through success and failure.
---

Read the qualified feature, settled decisions and the applicable charter. Pick a boundary that would otherwise leave policy in a caller. On authorization write the decision in the feature's `plan.md`; add a research document only when an actual unanswered question warrants one. For the pickup counter, the plan could be:

```markdown
# Collection counter plan
The scan form passes its raw input to the lookup operation. With a known slip the operation returns a shelf; the form renders it. With an empty scan it returns “Scan a slip” before calling the shelf directory. The form never chooses a previous parcel or shows a slip code.

Direct alternative: let each form call the shelf directory. Every caller would then have to identify empty input, suppress the lookup and choose a privacy-safe response. Keep that decision in the lookup operation; the form only renders the result.

Exercise the empty case with the form and a recording directory: expect the prompt and zero calls. For a known slip, use an approved scanner sample and expect its assigned shelf. Do not invent a sample if one is unavailable.
```

Re-read `vibe process status --change <mount>:<feature> --with-gates --json`. Under `core`, the example changes plan to done and tasks to ready. Those are file states, not confirmation of the design, availability of a sample, or permission to implement.

Before finalizing the design, run a prior-ADR alignment check: inspect governing architectural decision records for this node, cite each controlling decision in `plan.md`, and flag any conflict rather than silently diverging.
