# One fact, one checkable claim

Before: “After 15 minutes without activity the session expires. Signing out invalidates it immediately.” A session could expire on time yet survive sign-out. Give those failures different addresses:

```md
@fact:SESSION-IDLE-TIMEOUT A session expires after 15 minutes without activity. @spec/done

@fact:SESSION-SIGNOUT Signing out invalidates the session immediately. @spec/done
```

Keep the blank line. Two consecutive text lines are **one Markdown paragraph**: the second `@fact:` becomes text inside the first definition (a swallowed-definition error), not a sibling fact. A wrapped sentence or a qualifier that changes when the claim applies belongs inside its original paragraph.

## Pick the carrier that matches the decision

- **Paragraph:** use for a rule with conditions or exceptions. Keep “unless”, units and defaults attached to what they qualify.
- **Bullet or task:** one item per decision. Preserve task checkboxes; a checkbox is not evidence that a test passed.

  ```md
  - @fact:CACHE-EVICT-LRU A full cache evicts the least recently used entry. @spec/done
  - @fact:CACHE-TOUCH-ON-READ Reading an entry resets its recency. @spec/done
  ```

  ```md
  - [ ] @fact:CACHE-CAPACITY-LIMIT Decide the maximum number of entries per tenant. @spec/plan
  ```

- **Matrix:** put the marker at the beginning of the cell that owns the outcome. Keep column headings and inputs as context.

  ```md
  | Input | Result |
  | --- | --- |
  | Unknown session | @fact:SESSION-UNKNOWN Reply with HTTP 401. @spec/done |
  | Expired session | @fact:SESSION-EXPIRED Reply with HTTP 401. @spec/done |
  ```

- **Normative code, wire or config:** make the literal a code fact if changing its bytes or fields changes the contract. Put the marker and status on the line immediately above the opening fence, in the same owner; no blank line or intervening prose. Leave illustrative samples unmarked.

  ````md
  @fact/code:SESSION-EXPIRED-BODY Return this JSON body for an expired session. @spec/done
  ```json
  {"error":"session_expired"}
  ```
  ````

## Choose an ID and a status

Use `[A-Za-z][A-Za-z0-9_-]*`; prefer `UPPER-KEBAB-CASE` domain names like `SESSION-IDLE-TIMEOUT` and `CACHE-EVICT-LRU`. `FACT-1` and `ITEM-2` describe positions that change when a paragraph moves. Do not rename an existing address just because a heading or threshold changed.

Title, sections and facts share **one document-wide namespace**. Reserve the edition's requirement, scenario, `USN`, `USN-ACk`, `FR-NNN`, `SC-NNN` and principle IDs as well as archived tombstone IDs. Look beyond the current section and watch for structural IDs derived from headings, not just literal `@fact:` markers.

`@spec/plan` means the decision is pending; `@spec/work` marks a draft being worked out; `@spec/done` marks settled specification text. These describe the specification only. Never assert `@impl/done` or `@test/done` unless the corresponding code or tests have actually been verified. If maturity is unclear, ask the owner rather than promoting it.
