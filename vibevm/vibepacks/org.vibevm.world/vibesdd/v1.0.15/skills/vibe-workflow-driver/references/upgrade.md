# Upgrade

Before creating state, check the running workflow verbs and `upgrade` track support, never package semver. From the consumer root delegate to the CLI bootstrap: diagnose, start the supported track, read status and request next. Return its prompt, owner pause or refusal; never start on an unsupported verb or track.

Inventory the installed coordinates, constraints, lock hashes and projected skills. Propose a compositional update of the requested packages, not a blanket bump. Guard each manifest migration against the recorded input and stop on drift; a release version does not imply a manifest epoch. Compare the resolved closure and review local skill drift before replacing any projection. Record retained local edits and the checks on the migrated consumer.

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
