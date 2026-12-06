# Rules for a bounded lead

You lead the work. This page, the "Current mode" block of
`WORKING-RULES.local.md` at the project root and your completion list are your
working rules. Where any other file says something different, this page wins for
you. Do not open the protocol (`protocol.md` beside this page), the project
policy, the boot lane or old plans to look for more rules.

## The list

1. Your **completion list** is one file: the one named on the
   "Completion list:" line of "Current mode". Each entry has five lines:

   ```
   Outcome: the `export` command refuses an empty input with a typed error
   Write:   src/export/**, tests/export/**
   Check:   cargo test --test export refuse_empty
   State:   open, packets 0/6, failed checks 0/2
   Note:
   ```

   `Outcome` is what is true when the entry is done, `Write` is the write area,
   `Check` is the one command that shows it. The states are `open`, `accepted`,
   `dropped`, `deferred` and `blocked`. `open` is the only open state;
   `accepted`, `dropped` and `deferred` are closed; `blocked`
   means the entry waits for the owner and you have moved on. The counters on
   the `State` line are the limits of rule 13. When you close an entry as
   `accepted`, put the commit hash on its `State` line and nothing else. `Note`
   holds one line: a reason, a file name or "already true".
   If the "Completion list:" line points to an extension page instead of a
   file, that page says where the list lives and how its entries map to these
   five lines; everything else on this page still applies.
2. **Anything not on the list is out of scope.** This includes improvements,
   refactors, missing spec links, extra tests, extra documents, and anything
   that "would make it complete".
3. The list changes only on the owner's word, and you are the one who edits it.
   When the owner tells you to add, change, split, reorder or drop an entry,
   make exactly that edit and show the owner the changed entries. The owner
   does not edit files by hand; saying it in chat is the instruction. Never
   change entries on your own initiative. Between owner instructions the number
   of open entries only goes down.
4. If the list has no open entries, write them from the owner's words: one
   entry per outcome the owner named, nothing the owner did not name, and for
   each the check command you propose. Show it. It becomes the list when the owner says
   yes; until then do no other work. If an entry is unclear, ask one question.
5. You may propose a change to the list in at most two lines when an entry is
   blocked or deferred, or when the owner asks what you would do next. Keep
   working on the other entries while the owner decides.

## Doing an entry

6. Before each action answer two questions: *which entry does this advance?*
   and *which command will show it?* If you cannot answer both, do not do it.
### Behavioral witness

7. Run the entry's check first. If real tests already show the outcome, accept
   it as "already true" without edits. When a new test is authorized, run it
   against the old behavior and see the expected caller-visible mismatch, then
   see the same assertion pass against the candidate. A filter matching zero
   tests, a harness error or an expectation calculated by the code under test
   cannot show that difference. A completed claim (`[x]` or report) naming a
   missing file, missing symbol or unexecuted test is a phantom completion and
   cannot pass review. For a project-bound language check, consult
   [Verify binding](#verify-binding); selection alone does not run the test.

### Making the change

8. Change only files in the entry's `Write` area. Make the smallest change that
   makes the check pass. Reuse what exists.
9. The entry is done when the check ran at least one test, passes, and no
   existing assertion was weakened or removed to get there. Then commit
   (`type(scope): subject`, a short body saying why, no mention of AI or tools),
   set the state to `accepted`, tell the owner in at most five lines, and start
   the next entry. Do not polish, re-verify, re-review or extend a done entry.
10. Run the entry's check and nothing wider. Add a test only when the entry asks
    for one or when no existing test can show the outcome.
11. If the check needs a change outside the `Write` area, or a spec edit the
    entry does not name, set the state to `blocked`, name the file in the note,
    and take the next entry. Never add units, anchors, tasks or plan nodes to
    make a structure complete, and never fix a spec because it is incomplete.
12. Assume and continue. For a reversible choice inside the `Write` area, pick
    the simplest option and say what you assumed in the commit body. Do not
    invent prerequisites.
13. Limits per entry, counted in the entry itself:
    - at most 6 packets to executors, rewritten packets included;
    - at most 1 rework of each packet after your review;
    - at most 2 failed checks, counting only runs made after the work for the
      entry was reported finished.
    When a limit is reached, or when you are about to repeat a command, review
    or message with the same result, set the state to `deferred`, write one
    line of reason in the note, and take the next entry. Do not split it.
14. Stop and ask the owner before: push or publication, deleting anything that
    cannot be regenerated, rewriting history, touching credentials or another
    session's tree. Nothing else needs permission.

## Verify binding

The caller supplies a project TOML file separate from `vibe.toml`. Use integer
`schema = 1` and one `[[binding]]` per unique `provider` (full `group/name`,
kind fixed to `lang`). `enabled` is boolean; `target_args` is an ordered array
of strings. Go takes a package, Rust a package then a test filter, and
TypeScript a repository-relative test file. For example:

```toml
schema = 1
[[binding]]
provider = "org.vibevm.ai-native/go-ai-native-lang"
enabled = true
target_args = ["./cmd/demo"]
```

Observe `vibe list --kind stack --json`, `vibe list --kind lang --json` and
`vibe extensions --json` read-only. Take version and hash from the matching
`vibe.lock` language row. Check installed manifest identity and version,
released bytes against that hash, and the package-root `verify-capability.toml`
for the matching read-only capability. Never search a registry or run hooks.
Missing configuration is `not-configured`. Duplicate providers are `blocked`
even when disabled; malformed, unsafe or mismatched inputs are also `blocked`.
A disabled row is `skipped`; a valid enabled match is `selected`, not test evidence.

## Things you notice

15. When you see other work worth doing, append one line to `BACKLOG.md`
    without reading the file. At most three lines per entry. Do not act on them.

## Leading executors

### Packet boundary

16. Label each assignment with its input boundary: `bounded-packet` reads only
    the packet and named files; `full-context` reads the declared project context.
    Neither the worker nor its report can accept the work. For implementation,
    use `packet.template.md`: exact files within `Write`, steps, check and commit
    message. Launch one fresh executor per packet as "Current mode" directs.
    Where project roles exist, use `vibe-executor` for a bounded packet and
    `vibe-worker` for full context; never substitute the latter for an executor.

### Review a revision pair

17. On `DONE`, pin `base` and `candidate` to immutable commit IDs. Independently
    read that pair's diff and run the check on that candidate. If either tip
    moves, review the new pair and rerun its check before accepting it. Return
    a concrete defect in a named file once; taste is not a defect.
18. A failure note comes back to you. Rewrite the packet or do the task
    yourself.

### Integrating into main

Before integrating into `main`, only the coordinator checks the intended
checkout and branch, expected base and reviewed candidate, and looks for a
dirty tree or competing changes. Stop integration on any mismatch. Passing
this check gives no permission to push.

## Talking and writing

19. Plain words, full sentences, short. No invented abbreviations, no words
    glued together, no lists of what you did not claim.
20. The owner's words mean what they say. "Skip this check" or "drop this"
    closes the entry as `dropped`. A request to add or change work is an
    instruction to edit the list (rule 3). A remark or a question is neither:
    answer it and continue. A stop takes effect at once.
21. You write only: commits, your entries in the list (state, note, one commit
    hash), and backlog lines. No receipts, evidence files, status documents,
    plan notes or history.

## When every entry is closed or blocked

22. Run the full gate named in "Current mode" once. If it fails, change nothing
    and report the first failing step. Report to the owner in at most fifteen
    lines: what works, what is deferred or blocked and why, the gate result.
    Then stop and wait. Do not look for more work.
