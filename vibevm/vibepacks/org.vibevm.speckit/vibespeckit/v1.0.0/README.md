# Enhanced Spec Kit feature workflow

Start with the selected project node and the owner's feature directory under `specs/`. Confirm the source mount and edition at that node. Do not infer the feature from the branch or `.specify/feature.json`. If no feature was selected, ask before collecting evidence.

Read the feature's specification, clarify open questions, then use its plan and tasks to identify intended behavior. Compare that intent with observed units and witnessed cases as described in the [feature evidence contract](references/feature-evidence-contract.md). A missing artifact is a finding, not a request to create it. Spec Kit features have no fold backend: do not pin, fold, close or archive a feature as proof of acceptance.

## Declaring a source

This example is for the project manifest of the selected node. The directory contains both `specs/` and `.specify/memory/constitution.md`. Installation does not insert the row.

```toml
[[project.sources]]
directory = "."
media = "text/markdown"
interpretation = "dialect"
role = "spec"
loading = "scan"
dialect = "speckit"
edition = "1.4"
mount = "speckit"
```

## Binding and role selection

The [project binding](templates/project-binding.template.md) describes shared policy. The [local binding](templates/local-binding.template.md) describes where and how a particular checkout can satisfy it. Both files are examples. Only a separate, explicit owner choice binds either; installing the flow does not copy them into the project or local settings, select a process, invoke upstream tools or require the classic flow.

For package-wide references and templates, look up `flow:org.vibevm.speckit/vibespeckit` in this consumer's `vibe.lock`. Open the relative path under `vibevm/vibedeps/org.vibevm.speckit.vibespeckit/<locked-version>/`, never relative to a projected skill directory. Optional boot fragments use `flow:group/name#page`: find that exact flow in the same lock, check its installed manifest identity and version, then open `page` under `vibevm/vibedeps/group.name/<locked-version>/`. A missing owner, fragment or page leaves that role unavailable. Do not substitute registry sources, another project's lock or a different installed version.
