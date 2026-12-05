# Deslop

Before creating state, check the running workflow verbs and `deslop` track support, never package semver. From the consumer root delegate to the CLI bootstrap: diagnose, start the supported track, read status and request next. Return its prompt, owner pause or refusal; never start on an unsupported verb or track.

Record observations before proposing deletion. For DCE (dead code), witness the affected entry points and observable behavior with and without the candidate. For DSE (dead specs), trace consumers and successor obligations and verify that no live contract loses coverage. For DTE (dead tests), demonstrate which remaining test catches the same behavioral regression. Unknown reachability or an unwitnessed obligation blocks deletion. Give the candidate diff, witnesses and digest to a fresh skeptic; record counter-evidence and resolve the digest gate for that exact diff before deletion. A changed diff needs a new review and digest.

## Classify each fact before staging or folding

Validate with `FactStatus::parse`, `ArtifactRequirements::parse_csv` and `resolve_terminal`. Canonical `ArtifactKind` order: `specification`, `implementation`, `verification`, `documentation`, `decision`, `research`, `plan`, `disposition`, `external`.

| Source claim | Status and requirements |
|---|---|
| Code-backed behavior | Stage `spec/done`, `requires="implementation,verification"`; advance only on real edges and green witnesses. |
| Self-carried non-code norm | `spec/done` with the matching single kind: `specification`, `decision`, `research`, `plan` or `disposition`; retain the intended `audience`. |
| Documentation only | `doc/done` (self-carried), or `spec/done` with `requires="documentation"` and `audience`; classify every migrated live fact explicitly. |
| Machine schema | `spec/done` with owner-selected `specification,implementation,verification`, `specification,external` (nonempty `ref`) or `specification`. |
| Retirement or merge | `spec/void`, no `requires`; retain `heir` for a merge. Demotion retires the code claim or explicitly reclassifies it as `decision` or `specification`. |

Do not emit `unclassified` migrated facts. Preserve `requires`, `audience`, `action`, `actionstage` and `ref` across folds; never attach `requires` to any `*/void` tombstone.
