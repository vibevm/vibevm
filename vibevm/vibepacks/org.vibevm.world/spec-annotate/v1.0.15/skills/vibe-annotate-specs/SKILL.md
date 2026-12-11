---
name: vibe-annotate-specs
description: Annotate existing native Markdown, OpenSpec 2.2 or SpecKit 1.4 specifications with stable section and fact IDs, without migrating the document or requiring code linkage.
---

# Annotate a specification in place

Use this when a reader needs to point at one decision rather than quote a page. Preserve the author's meaning, including uncertainty, exceptions, quantities and modal verbs. Code linkage (`specmark`) is off unless explicitly requested; this workflow needs no code changes.

## 1. Find the authored file

Identify the selected checkout, its Vibe project node and any declared dialect mount **before editing**. Match the file to its mount and edition, not just its extension.

| Topology | Where to edit |
| --- | --- |
| Normal | Edit native specs or project-mounted dialect sources in the project tree. |
| Isolated Stealth | Start at the selected `<vibe_dir>`; edit the native spec or project-mounted dialect source there. Do not copy specs to the target repository. |
| Overlay Stealth | Keep native specs and project-mounted sources in `<vibe_dir>`. For a target-mounted dialect, edit its declared directory in the bound `<source_dir>` checkout. Do not edit the Vibe-side mirror. |

Never edit generated XML, `.vibe/mirrors/` or `vibedeps/`. Do not move files across stealth boundaries, or convert an OpenSpec or SpecKit document to XML. If you cannot identify a unique source and binding, stop and ask which checkout to annotate.

## 2. Split decisions before naming them

Read [Semantic decomposition](references/semantic-decomposition.md). Under each owner heading, ask: could one clause be false while the other is true? If so, split them. Keep rationale as prose. Choose one durable domain ID per claim and check it against the entire document, including derived and archived IDs. Assign `@spec/plan`, `@spec/work` or `@spec/done` according to the decision's maturity. Do not infer `@impl/done` or `@test/done` from an accepted specification.

## 3. Apply the edition's rules

| Authored path (relative to its root) | Guide |
| --- | --- |
| `vibevm/vibespecs/**/*.md` | [Native Markdown](references/native-markdown.md): anchor the title and decision-owning headings. |
| `openspec/specs/**`, `openspec/changes/**` | [OpenSpec 2.2](references/openspec-2-2.md): keep upstream requirement/scenario names and delta headings intact. |
| `specs/**`, or the consumer's .specify/memory/constitution.md | [SpecKit 1.4](references/speckit-1-4.md): keep story, requirement, success-criterion and principle identities intact. |

## 4. Verify the authored source and the resulting project

Use the same selected Vibe node and, for overlay, the same bound source checkout throughout. For native Markdown, run `vibe spec fmt --check <file.md>` with paths relative to the project's specs root (for example, common/SESSION.md). If it reports formatting differences, run the same command without `--check`, inspect the diff and check again. For OpenSpec or SpecKit, run `vibe dialect check`. Review diagnostics at the authored lines. For `invalid-key`, correct the name; for `duplicate-key`, keep the established identity and rename the new claim; for `unsupported-construct`, fix the paragraph boundary, preamble placement or fence attachment rather than dropping the decision.

Run `vibe install --offline` from the selected project to refresh installed projections and applicable mirrors, then `vibe check`. Require **zero errors**. Inspect the diff against the original: each decision should still have its conditions and exceptions, and upstream structural names should be unchanged. Report the edited source, commands and results; an unavailable mount or failed check is not a pass.
