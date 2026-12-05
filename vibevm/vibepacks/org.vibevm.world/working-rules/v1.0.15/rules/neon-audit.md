# Mode 1: Audit

Use this card as the open lead. The audit describes what the product does and
which choices belong to the owner. Do not edit product code, write normative
facts or draft execution entries. Revise concept documents only on request.

1. **A0 — Set the baseline.** In `audit/SCOPE.md`, name the question, areas in
   and out of scope, and the baseline SHA. In `audit/BASELINE.md`, record observed gates:
   command, result and revision. Mark anything you could not run as unverified.

### Settle a term with a case

In `audit/GLOSSARY.md`, try both meanings on the same case. For example, is a
paused job “active”? Counting jobs that occupy a slot includes it; counting
jobs that can make progress excludes it. Record which count the owner means,
then use that term with the same meaning in scenarios and checks.
2. **Collect independent observations in parallel.** Give each fresh read-only
   area scout a boundary and the baseline. Ask for claims tied to a path, test
   or reproducible observation. Have a consistency auditor check agreements
   across areas and a cold system/UX skeptic try the end-to-end user paths.
   Include a peer architect only with the owner's permission and when available.
   Use owner-permitted independent sessions or a manual fresh-session handoff;
   if a required reviewer is missing, report the gap rather than reviewing
   your own work.
3. **Triage.** In `audit/TRIAGE.md`, record each finding's severity, evidence,
   verification result and disposition. Verify high-severity findings against
   the baseline. Cite counter-evidence when rejecting a finding. Allow one
   rebuttal per contested axis, then record what the evidence settles and what
   remains a choice.

## Decisions ready for the owner

Settle checkout facts at the baseline before asking for a decision. If the
evidence is unavailable, mark the fact unknown. In `audit/DECISION-SHEET.md`,
group independent choices for one round. Hold a dependent question until the
parent answer makes it relevant; discard it if that branch closes. Explain the
consequence of each option and label your recommendation as advice.

## Product freeze

Record the owner's explicit selection for each live fork beside the question
in `CONTRACT.md`. Neither advice, silence nor permission to skip a prompt
counts as a selection. Leave missing selections open at every control level.

Only after all answers are recorded, confirm the resulting contract at a
separate `architectural` gate. Apply this table before entering Mode 2:

| Product freeze | Control level | Action |
| --- | --- | --- |
| Selection missing | strict, yolo-arch-guard, yolo | keep the question open; no Mode 2 |
| All answers recorded | strict, yolo-arch-guard | await human contract confirmation |
| All answers recorded | yolo | record automatic confirmation, never a human answer |
