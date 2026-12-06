# VibeOpenSpec

`org.vibevm.openspec/vibeopenspec@1.0.1` is the enhanced flow for `openspec/2.2`. The edition identifies the source format, not a required version of the upstream CLI. Neither the classic setup package nor a planning provider is needed to read the [binding contract](references/bindings-contract.md).

The ordinary public entry is `vos`; names such as `vos-apply` identify individual actions. These names do not guarantee that the current loader has a card or accepts a particular slash command. Check the installed manifest and the selected loader's project projection before invoking a skill. If the card is missing, report that rather than substituting an upstream `openspec` action.

Transitions require an explicit request naming the direction. `openspec-to-vibeopenspec` and `vibeopenspec-to-openspec` belong to the enhanced flow; `openspec-to-vibesdd` belongs to the native flow `org.vibevm.world/vibesdd@1.0.17`. Neither installing files, projecting a transition card nor invoking `vos` requests a migration.

Install leaves the binding templates as examples in the package. It does not choose a change, create a binding, or select a default process.
