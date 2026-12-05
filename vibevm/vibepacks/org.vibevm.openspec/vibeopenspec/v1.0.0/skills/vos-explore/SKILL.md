---
name: vos-explore
description: Investigate an OpenSpec question against the full scenarios and the implementation without editing either.
---

Start with the question, the selected source and implementation roots, and the change ID if there is one. Read the affected baseline requirements **with all their scenarios**, the change deltas, and the code and tests that callers actually reach. Inspect scoped coverage (`vibe change review ID --with-coverage` for a change); a verification link is not evidence that a test ran.

Report **Observed** with a file, scenario or check result; **Unknown** with the missing evidence; **Proposed** with the behavior that would differ. If a term has two meanings, pick one case where they predict different results. For example, would a “completed” delivery with no receipt disappear from the retry list? Check the scenarios before asking the owner to choose.

Return the answer or the remaining question. Write nothing. If a finding merits capture, name the destination and proposed text; wait for explicit consent to that edit. Agreement with the finding is not consent to capture it.
