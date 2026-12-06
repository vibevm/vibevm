# Classic Spec Kit bridge

Use this flow when a team wants to keep working in its upstream checkout. Install it in a **separate Vibe consumer**. Add this requirement to the consumer's `vibe.toml`:

```toml
[requires.packages]
"flow:org.vibevm.speckit/speckit" = "=1.0.0"
```

From that consumer, run `vibe --offline install --registry <local-registry>` with the path to the registry containing this release. The lock and installed card belong to the consumer. Open `vibevm/vibedeps/org.vibevm.speckit.speckit/1.0.0/skills/speckit-classic-setup/SKILL.md` there and give it the path to the vanilla checkout. No Vibe manifest belongs in that checkout for discovery.

## What the pin means

The authored Markdown recipe is frozen at `speckit/1.4`, with a 1.4.5 reference corpus. The separate runtime qualification target is released `specify-cli` **1.4.8** with the Codex integration and Bash scripts. Identifying that version is not a runtime qualification. Other releases, integrations and custom presets may differ.

Upstream provides nine agent intents. The loader chooses their spelling (for example `/speckit.plan` versus `$speckit-plan`); these are **not Python CLI subcommands**.

| Intent | Upstream work |
| --- | --- |
| constitution | Agree on or amend project principles. |
| specify | Describe the feature and its expected outcome. |
| clarify | Resolve open questions in that specification. |
| plan | Choose how to build it and record the design. |
| tasks | Break the plan into ordered work items. |
| analyze | Compare the spec, plan and work items for gaps. |
| checklist | Write questions for a requirements-quality review. |
| implement | Carry out the selected tasks. |
| converge | Compare delivered behavior with intent and record remaining work. |

This bridge is UPL-1.0. GitHub Spec Kit is separately licensed under MIT; supply its tool yourself. To install the pinned upstream `specify` 1.4.8 CLI through Vibe as a separate app package, run `vibe install -g org.vibevm.speckit/specify-cli@=1.4.8`. This flow pack itself contains no upstream runtime, templates, prompts or scripts. It does not choose a Vibe process or install upstream extensions.

For enhanced attachment, the owner is `speckit-to-vibespeckit` in `org.vibevm.speckit/vibespeckit@1.0.0`. For direct native graduation, the owner is `speckit-to-vibesdd` in `org.vibevm.world/vibesdd@1.0.18`. Neither is needed for classic discovery or called by this pack.
