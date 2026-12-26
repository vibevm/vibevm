# Preparing work for a bounded lead

This page is for an open lead who turns a large goal into a completion list
that a bounded lead (`lead-bounded.md`) will execute. A bounded lead is good at
finishing a well-shaped entry and bad at deciding what the entry should be. Do
all deciding here, before the hand-off. The bounded lead never decomposes,
never adds entries, and never reads the material you decomposed from.

## Choose the next page

Follow only the row that fits the request. An installed planning package alone
is not a binding. If a claimed binding points elsewhere, stop and ask for the
correct binding; do not substitute another plan. Small edits need no mode card.

| Request and condition | Read | Stop condition |
| --- | --- | --- |
| Audit open product choices | [Mode 1: Audit](neon-audit.md) | Stop before drafting entries. |
| Decompose a confirmed contract | [Mode 2: Decompose](neon-decompose.md) | Stop if a selection or contract confirmation is missing. |
| Single-repo `*-do`, Entry Point B: execute an authored, pinned change | [Mode 2: Decompose](neon-decompose.md) | Run Gate F cold entry review, then use [The list](lead-bounded.md#the-list); do not repeat Mode 1 audit. |
| Live product journey audit `*-fix` | [Continuous product audit](product-fix.md) | Keep repos read-only; stop at Owner Gates 1 and 2. |
| High-uncertainty or multi-domain `*-do-big`: `3+` coupled domains or unproven technical physics | [Multi-domain high-uncertainty delivery](do-big.md) | Stop at Owner Gate 1 before spikes/dual-plan, and at Owner Gate 3 before wave decomposition or coding. |
| Multi-party `*-do-group`: `N >= 2` repositories or autonomous leads | [Multi-party group delivery](do-group.md) | Stop before coding until the human Owner Gate and unanimous `T0-FROZEN` are recorded. |
| Use the unbound list | [The list](lead-bounded.md#the-list) | Use the named completion list; do not look for a private plan. |
| Use an exact project and goal binding | [The list is the plan](with-quickplan.md#the-list-is-the-plan) | Stay within the matching plan and goal; stop on mismatch. |
| Verify either list | [Behavioral witness](lead-bounded.md#behavioral-witness) | Read and report existing evidence. If it is missing, stop; do not delegate a repair or publish. |

## Why bounded leads spiral

These are the observed causes. Each rule below removes one of them.

- **Open denominators.** A goal like "deliver the useful rest of the design"
  has no end the lead can see. The lead keeps finding more work, because more
  work exists.
- **Structure that invites completion.** Specs with ontologies, crosswalks,
  historical IDs and status columns read as "make this whole". The lead fills
  gaps that no user will ever notice.
- **Choices inside the entry.** "Decide whether", "pick a format", "consider".
  Each choice becomes research, then a document, then a new entry.
- **Checks that cannot fail or cannot pass.** Hedged acceptance ("no X is
  claimed"), checks that already pass, and checks that need the whole gate.
  The lead cannot tell done from not done, so it re-verifies forever.
- **Too much context.** Long rules, the whole plan, the boot lane. The lead
  treats every sentence as an obligation.

## The procedure: scout, decompose, skeptic, revise

Run it with independent helpers (subagents or workers), not in your own head:
an author cannot see the gaps in its own entries. Each step is a separate
helper with a fresh context, and each returns structured data, not prose.

1. **Scout** (one helper per area, read-only). Input: the area, the old plan
   items for it, the code. Output per item: what is true today with evidence
   (a file path, a test name, a command), what is missing, the user value, the
   owning module. Old status labels are claims; the code is the fact.
2. **Recover intent** (one helper per area, read-only). Input: the scout's
   records plus the original intent of each item. Output: the intent restated
   for today's architecture, grouped into capabilities, with a disposition for
   every item (in a capability, already served by named code, owned elsewhere,
   no user-visible intent). Skip this step when nothing is historical.
3. **Decompose** (one helper per capability). Input: the capability record,
   this page, the bounded lead's page and the packet template. Output: entries
   in the five-line form plus test, files to read, steps, pre-made decisions,
   the tempting overreach, and any question only the owner or you can answer.
4. **Skeptic** (one fresh helper per capability). It plays the weak model
   receiving the entries cold, with only each entry, the files it names and
   the bounded lead's and executor's pages. It verifies every code fact and
   returns a list of problems, each with a kind (open decision, check that
   cannot fail or already passes, write area too small, too big, hidden
   prerequisite, invitation to scope creep, wrong code fact, vague outcome)
   and a concrete fix. Give it the known traps (rules 19-33) as a checklist.
5. **Revise** (one helper per capability, skipped when the skeptic found
   nothing). Input: the entries and the problems. It checks each problem in
   the code, fixes the real ones, keeps an entry unchanged where the skeptic
   was wrong and says why.
6. **You decide** the questions that came up, write each answer into the plan,
   apply mechanical fixes across all entries (checks through the zero-test
   wrapper, no machine paths, dependencies resolved to real ids), and only
   then hand the list over.

Run the steps as a pipeline: a capability's skeptic starts as soon as its
decomposition is done, without waiting for the others. Keep the helpers'
results in files beside the plan so the next planner can reuse them.

Measured on vibevm, 2026-11-22: the skeptic found problems in every one of
35 capabilities (3 to 10 each); after revision the bounded lead closed all 19
entries of two goals with no rework and no failed check.

Prompt skeleton for the skeptic, to adapt:

```
You are a skeptical reviewer playing a weaker executor model that receives
these entries cold, with only each entry, the files it names, <bounded lead
page> and <executor page>. Find every place where it would loop, guess,
overreach or fail: open decisions, checks that cannot fail before or cannot
pass after, checks already passing, write areas too small for the steps,
entries too big, hidden prerequisites, wording that invites completing a
structure, wrong code facts (verify each against the code). Known traps:
<rules 19-33>. Return problems with kind, detail and a concrete fix.
Entries: <entries>
```

## Before you write any entry

1. **Inventory against the code, not against the old plan.** For every
   historical item, find out what is true today, with a file path or a test
   name as evidence. Old status labels are claims, not facts.
2. **Recover the user intent, then restate it for today's architecture.** An
   old design often has the right intent and the wrong form. Rewrite it in
   terms of today's commands, crates and data files. Drop only items with no
   behaviour a user would notice, or items that today's product already
   serves (name what serves them).
3. **Group into capabilities.** A capability is something a release note
   could announce. Entries come from capabilities, never from historical IDs.
   Historical IDs stay in a mapping table for you. The bounded lead never sees
   it.
4. **Answer the product questions yourself or get the owner's answer before
   hand-off.** A question left in the list becomes a loop.

## Writing an entry

### A slice a caller can demonstrate

5. Take the shortest path across the layers from a caller's action to its
   visible result. Put that result in `Outcome` and its demonstration in
   `Check`. For example, a reader can reopen a saved bookmark at the same
   paragraph; creating a storage table alone does not demonstrate that.
   No predecessors does not mean ready: record missing permission, evidence or
   human observation in `Note` and continue with a ready entry.
6. **Name the test before it exists.** Give the test file and test function
   name, and the exact check command filtering to it (for example
   `cargo test -p vibe-install --test uninstall configured_entry_removed`).
   Before the work, the command runs zero tests or fails. After, it passes. Run
   it yourself once to confirm it does not already pass.
7. **Pre-make every decision.** Command names, flags, output fields, error
   text, file locations, type names, where the test fixture lives. Write them
   into the entry's note or the packet. If you cannot decide, the entry is not
   ready.
8. **Write area as globs, as narrow as possible.** If the change needs a spec
   edit, either make the spec edit yourself before hand-off or name the spec
   file in the write area with the exact unit to add. Never "update specs as
   needed".
9. **Size: at most about 500 changed lines and one crate plus its tests.**
   Split larger work into entries that each leave the build green and each
   show something.
10. **State the tempting overreach.** One line in the note: "Not in this
    entry: …" naming the most likely scope creep (a refactor, a second
    command, a migration of other callers).
11. **No entry whose outcome is a document, an inventory, a receipt, a
    re-qualification of working behaviour, or spec completeness.**
12. **No negative or hedged acceptance.** "Refuses with error E" is fine.
    "Does not claim X" is not an outcome.

## Shaping the list

13. **Order by real prerequisites only.** An entry depends on another only if
    its check cannot pass without the other's code. Independent entries get
    disjoint write areas so they can run in parallel.
14. **Keep the open list short**: about 15 entries per goal. Put the rest in
    later goals with their own lists. A list that looks endless is endless.
15. **Make it executable without the source material.** The bounded lead
    reads the entry, the packet template and the files it names, nothing
    else. If an entry needs the design document to make sense, move the
    needed sentence into the entry.
16. **Pass the work through a skeptic before hand-off** (the procedure above, steps 4-5). Have someone else try
    each entry cold: is any decision left open? Can the check fail before and
    pass after? Is the write area enough? Fix what they find. Do not hand off
    an entry that failed this.

## What a skeptic finds in a first decomposition

Measured on ADVANCED-ARCHITECTURE (2026-11-22). A strong model decomposed 17
capabilities into 62 entries. A second strong model then read every entry
cold, as the weak lead would, and found 3 to 9 problems in **every** capability
(82 in total). By kind: wrong code facts 19, hidden prerequisites 12, vague
outcomes 10, write areas too small 9, checks that already pass or cannot fail
10, open decisions 4, invitations to scope creep 3, other 20. So rule 16 is
not optional. The recurring traps, with the fix for each:

19. **A name filter that matches nothing passes.** `cargo test <filter>` exits
    0 when no test matches, so a check for a test that does not exist yet
    passes before any work. Run checks through a wrapper that fails when no
    test ran (in vibevm: `bash tools/cargo-test-ran.sh <cargo test args>`), or
    pin the count. Never chain an already-passing test into a check with
    `&&`: the entry then looks "already true".
20. **Code facts drift from memory.** Quote current signatures, field types
    and variant lists from the code, not from a design document. Verify each
    one before hand-off.
21. **Hidden prerequisites.** Name them in the entry. In vibevm these are:
    gitignored tool binaries a fresh worktree lacks (`tools/jtd-codegen`);
    generated files (`specmap.json`, generated wire types); every literal of a
    struct that gains a field (grep `Name {` across the workspace); every
    caller of a renamed helper; every file of a moved module tree.
22. **File-length gate.** Run `wc -l` on every file an entry grows. Near the
    limit, the entry puts new code into a new child module.
23. **Spec edits.** The spec file is in the write area and a step applies the
    edit. The entry that first emits a spec marker also creates its anchor.
    A fact becomes done only in the entry that makes all of it true.
24. **Cite by name, not by line.** Line ranges rot as soon as an earlier entry
    lands in the same file. Pin the brief to the planning commit and treat
    line numbers as hints.
25. **Exact bytes.** Give literal text (doc comments, TOML, fixtures) in fenced
    blocks, unescaped. Never use "…" in text that must be reproduced.
26. **Lint gates.** Refactors leave dead fields and test-only imports. Say how
    the entry handles them when the gate runs lints with warnings as errors.
27. **State words.** Do not use `blocked`, `deferred` or `accepted` for data
    inside an entry. They collide with the list's states.
28. **Machine paths.** No absolute paths or machine settings in checks.
29. **Generated files need project state that task worktrees lack.** A
    regenerated map or index (in vibevm: `specmap.json`, which needs a
    gitignored authority file written by an install) cannot be rebuilt in an
    isolated worktree. Plan it as a lead step on the main tree after the
    executor's commit is applied, not as an executor step.
30. **Isolated worktrees start from the remote default branch,** not from the
    local branch the lead works on. The first step of every packet
    fast-forwards the worktree to the lead's branch, or the brief is missing.
31. **Compatibility with released clients.** When an entry changes a document
    that already released versions read (a release manifest, a registry
    record), check how the old reader reacts. A strict old reader turns an
    additive change into a break; the tolerant reader ships one release
    earlier.
32. **Questions still come up.** In the second round, 11 of 18 capabilities
    raised a question only the owner or the planner could answer. Answer them
    before hand-off and write each answer into the plan; an entry whose
    question is open waits as `blocked` with the question in its note.
33. **Repository gates that focused checks never run.** A focused check proves
    the behaviour, not the repository's structural gates (in vibevm:
    `conform`, which wants a spec edge and a doctest on every new public item
    and a 600-line file budget). Name those requirements in the entry, or the
    first full gate after the list fails on entries already accepted.

## After hand-off

17. Owner-directed changes go into the list as edits (rule 3 of
    `lead-bounded.md`); you do not re-plan behind the bounded lead's back.
18. Entries that come back `blocked` or `deferred` come back to you. Reshape
    them here. Do not ask the bounded lead to reshape them.
