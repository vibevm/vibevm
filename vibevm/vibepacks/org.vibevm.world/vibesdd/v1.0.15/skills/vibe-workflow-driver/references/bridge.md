# Bridge

Before creating state, check the running workflow verbs and `bridge` track support, never package semver. From the consumer root delegate to the CLI bootstrap: diagnose, start the supported track, read status and request next. Return its prompt, owner pause or refusal; never start on an unsupported verb or track.

Inventory the consumer manifest, lock, selected process and addressable baseline units at the starting revision. Present the bounded mixed-version enrollment diff at the architectural gate; preserve unrelated pins and historical units. Verify the resolved versions and process selection. Record intent and acceptance for a real baseline edit, pin the operation and replay against the merge target. Fold only the fresh reviewed diff, preserving sibling facts and their attributes.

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
