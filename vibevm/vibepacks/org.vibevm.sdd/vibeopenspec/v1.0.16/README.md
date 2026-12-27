# VibeOpenSpec

`org.vibevm.sdd/vibeopenspec@1.0.16` is the enhanced flow for `openspec/2.2`. The edition identifies the source format, not a required version of the upstream CLI. Neither the classic setup package nor a planning provider is needed to read the [binding contract](references/bindings-contract.md).

The ordinary public entry is `vos`; names such as `vos-apply` identify individual actions. These names do not guarantee that the current loader has a card or accepts a particular slash command. Check the installed manifest and the selected loader's project projection before invoking a skill. If the card is missing, report that rather than substituting an upstream `openspec` action.

Transitions require an explicit request naming the direction. `openspec-to-vibeopenspec` and `vibeopenspec-to-openspec` belong to the enhanced flow; `openspec-to-vibesdd` belongs to the native flow `org.vibevm.sdd/vibesdd@1.0.16`. Neither installing files, projecting a transition card nor invoking `vos` requests a migration.

Install leaves the binding templates as examples in the package. It does not choose a change, create a binding, or select a default process.

## Which package do I want?

| Package | Kind | Install / pin | Purpose |
| --- | --- | --- | --- |
| `openspec` | `flow` | `flow:org.vibevm.sdd/openspec@=1.0.16` | Read-only classic OpenSpec setup discovery and write preview. |
| `vibeopenspec` | `flow` | `flow:org.vibevm.sdd/vibeopenspec@=1.0.16` | Enhanced OpenSpec flow (`vos` / `vos-*`) with project bindings and checks. |
| `openspec-cli` | `app` | `vibe install -g org.vibevm.sdd/openspec-cli@=2.3.0` | Isolated upstream `@fission-ai/openspec` 2.3.0 CLI on Vibe's app `PATH`. |
| `vibesdd` | `flow` | `flow:org.vibevm.sdd/vibesdd@=1.0.16` | Native VibeSDD workflow and reviewed graduation from OpenSpec. |

## Delivery routes

Use `/vos-fix` for a read-only live product audit and remediation packets before delivery.

For ordinary OpenSpec 2.2 work use `vos-propose` → `vos-apply` → `vos-archive`. Choose `vos-do` for a bounded change, `vos-do-big` for a high-uncertainty multi-domain program with one change per wave, or `vos-do-group` for a contract shared by repositories. All bounded routes preserve the upstream change layout; one approved fold archives the change. For a campaign with several slices, the recommended quickplan package supplies `steward-campaign`.
