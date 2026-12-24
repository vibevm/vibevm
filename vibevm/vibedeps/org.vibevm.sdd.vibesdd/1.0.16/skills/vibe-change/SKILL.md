---
name: vibe-change
description: Explain current behavior, start an agreed change, or amend a retained contract.
---

Take a description or title/slug; resolve IDs and flags yourself. Never use `vibe spec new` or directly edit `vibespecs/` during open-change authoring.

## Explore

For a question about today, trace the caller, read the current rule and find its witness. Answer from the checkout without opening a change, question, plan or workflow session. Park unprovable legacy rationale as an open question; on an undecided proposal include a concrete counter-argument and a do-nothing or `kill` option. [Explore a cutoff race](references/start.md#explore).

## Start

For a new, agreed intent, use the short native path: `vibe change new --title "Limit retries"`. Cite each installed origin document separately for a bound change. Write intent and acceptance, then append and pin each new operation. Ask only when an unknown changes the contract, never to confirm the stated intent. Apply the Intent-Firewall on mixed prompts, check prior ADRs, keep closed-vocabulary terms consistent and cite single-source anchors. [Start and check a change](references/start.md#start).

## Update

For an amendment, use the existing ID. Compare the promise, row and witness before proposing an edit; prior completion is not evidence for a new promise. Apply the same Intent-Firewall, prior-ADR check, closed-vocabulary consistency and single-source anchor citation. [Preview and amend in place](references/start.md#update).

Author the delta at full grain, never as a summary: every requirement, scenario, literal vector, string, default, limit, refusal and key binding. Declare normative addresses in intent or acceptance as `spec://group/project/document#ID` or headings `## Requirement {#ID}` and `### Scenario {#ID}`.
