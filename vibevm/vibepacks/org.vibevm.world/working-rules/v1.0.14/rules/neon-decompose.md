# Mode 2: Decompose

Plan from the confirmed `CONTRACT.md`. The open lead prepares the list; nobody
implements its entries in this mode. If an owner selection is missing or the
contract has not cleared its architectural gate, stop before decomposition.

1. **Frame the design.** Name the user outcomes, design boundaries and
   milestones that follow from the contract. Send scouts to the baseline SHA
   to find what works today, with paths and tests. Where the work has history,
   recover the intent and say which behavior still needs to change.
2. **Stage D: specify missing norms (optional).** If an outcome depends on a
   rule the specifications do not state, specify it from the confirmed contract.
   Bring new product choices back to the owner rather than choosing by inference.
3. **F0: system-design review (optional).** When a design spans boundaries,
   ask an independent reviewer to trace a user path across them. Resolve design
   conflicts before splitting the affected milestone. F0 cannot clear entries.
4. **Decompose each milestone.** Follow the decompose, skeptic and revise
   procedure in [Preparing work for a bounded lead](decomposing.md). Give each
   entry one observable outcome, its read and write areas, exact check, real
   prerequisites and the decisions its executor would otherwise have to make.
5. **F: fresh cold entry review (mandatory).** Give an independent reviewer
   the entries, their named inputs and the receiving roles' pages, without
   the design discussion. Have them try each entry cold against rules 19–33.
   Use only owner-permitted independent sessions or a manual fresh-session
   handoff. If neither is available, wait; self-review cannot clear this gate.
6. **Revise and circulate.** Check each objection against the baseline. Correct
   the entry or cite the evidence for leaving it alone. The lead resolves
   questions within the contract and circulates decisions to the affected
   milestone authors and reviewers. Return changed entries for cold review.
7. **Validate and freeze.** Resolve dependency IDs, reject cycles and order
   overlapping write areas; entries scheduled in parallel must be disjoint.
   Run each check at the baseline to see it fail (including zero-test filters);
   name the observable result that will make it pass after implementation.
   Freeze the reviewed list and report the milestone order, checks and any
   entries still waiting on an answer. Hand the bounded lead the list, not the
   audit or design discussion. An executor receives only its packet and named pages.

## Where the list lives

With stewardship, the frozen list **is** the bound plan's phase/group/atom tree:
use phases for milestones, groups for related outcomes and atoms for entries.
Translate a leaf that `waits for the owner` to `blocked` and put the precise question in its `note`.
`awaiting-owner` is a workflow pause, not a plan state; a blocked leaf does not
pause the other independent entries.

Without stewardship, freeze the completion list named by the working-rules
binding. Do not seek or create a private plan. The report points to the one
list; it does not become another list to maintain.
