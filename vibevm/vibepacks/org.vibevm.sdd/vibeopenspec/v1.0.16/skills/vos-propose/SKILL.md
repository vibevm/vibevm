---
name: vos-propose
description: Turn an agreed OpenSpec change into a proposal, capability deltas, design and demonstrable tasks.
---

Confirm the intent, change directory and implementation root. Apply an **Intent-firewall** on mixed prompts: partition requests into in-scope spec/change work versus deferred `Next Actions`, and never execute out-of-scope implementation or operations. For a new ID use the creation preflight in `vos-new`; for an existing ID confirm reuse and preserve earlier work. Inspect baseline scenarios, prior ADRs, callers, tests and current change files before asking questions. Settle factual discrepancies from those sources or mark them unknown. For each product choice that can be decided now, give a recommendation and what the alternative changes. Defer dependent questions until their parent is decided. Record the owner's actual selection separately from your advice; silence does not settle a fork.

If a consequential choice remains, identify what it blocks and stop. Ordinary proposal and bounded `vos-do` are alternatives. Offer read-only import of the existing work for Neon audit only as an explicit option; do not start a second plan or restart the first.

With the choices settled, write only inside the agreed change:

- `proposal.md`: caller need, scope, exclusions and the individual new or changed capabilities. Keep motivation here or in the design; introductory delta prose need not survive a fold.
- `specs/<capability>/spec.md`: choose the operation by its effect on the baseline. A new prohibition needs `## ADDED Requirements` with a negative scenario showing the forbidden action and observable refusal. `REMOVED` retires an existing requirement; removal of an absent target can replay as already applied and establishes no prohibition. A `MODIFIED` requirement replaces the whole block: retain scenarios still promised. Prefer stable ASCII titles for new addresses; Unicode titles are valid. Russian bodies are fine with English grammar markers such as `### Requirement:`, `#### Scenario:`, `WHEN` and `THEN`.
- `design.md`: trace a real caller. State its preconditions, result, failure and how each is observed. Compare direct invocation: which policy would move to the caller without the proposed boundary? Note any prior-ADR alignment or conflict.
- `tasks.md`: give each slice a caller-visible outcome, a concrete check and its blockers. Start with a demonstrable path, not a layer of scaffolding.

Keep closed vocabularies (finite status, mode and state sets) verbatim across proposal, specs, design and tasks; cite canonical constraints by address rather than copying normative prose.

Report concrete files, uncovered scenarios and remaining review decisions. Use `vibe change review ID` to identify affected targets; drift from an accepted basis goes back to review, never automatic repinning. Preview the proposed fold with `vibe change fold ID --plan-only`; stop at plan review, without implementation or baseline writes.
