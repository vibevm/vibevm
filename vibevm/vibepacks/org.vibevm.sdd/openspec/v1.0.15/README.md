# OpenSpec classic setup

Install `flow:org.vibevm.sdd/openspec` at `=1.0.15` for the [setup skill](skills/openspec-classic-setup/SKILL.md). Its [first-run card](skills/openspec-classic-setup/references/first-run.md) helps you preview what your local `@fission-ai/openspec` 2.3.0 would write. That pin identifies the external program, not the Vibe OpenSpec dialect edition (2.2).

Installing this flow does not initialize `openspec/`, install the external program, or register its workflows. To install the pinned upstream `@fission-ai/openspec` 2.3.0 CLI through Vibe as a separate app package, run `vibe install -g org.vibevm.sdd/openspec-cli@=2.3.0`. Removing the setup skill does not undo a separate upstream installation.

## Which package do I want?

| Package | Kind | Install / pin | Purpose |
| --- | --- | --- | --- |
| `openspec` | `flow` | `flow:org.vibevm.sdd/openspec@=1.0.15` | Read-only classic OpenSpec setup discovery and write preview. |
| `vibeopenspec` | `flow` | `flow:org.vibevm.sdd/vibeopenspec@=1.0.15` | Enhanced OpenSpec flow (`vos` / `vos-*`) with project bindings and checks. |
| `openspec-cli` | `app` | `vibe install -g org.vibevm.sdd/openspec-cli@=2.3.0` | Isolated upstream `@fission-ai/openspec` 2.3.0 CLI on Vibe's app `PATH`. |
| `vibesdd` | `flow` | `flow:org.vibevm.sdd/vibesdd@=1.0.15` | Native VibeSDD workflow and reviewed graduation from OpenSpec. |

## Related skills, by owner

These are catalogue links for reading the instructions, not commands. None is a dependency or runs on setup, install or uninstall.

| If you want to… | Read | Owning package |
| --- | --- | --- |
| Attach Vibe checks to an existing OpenSpec tree | [openspec-to-vibeopenspec](../../vibeopenspec/v1.0.15/skills/openspec-to-vibeopenspec/SKILL.md) | `org.vibevm.sdd/vibeopenspec@1.0.15` |
| Leave the enhanced workflow and continue with upstream | [vibeopenspec-to-openspec](../../vibeopenspec/v1.0.15/skills/vibeopenspec-to-openspec/SKILL.md) | `org.vibevm.sdd/vibeopenspec@1.0.15` |
| Stage a reviewed import into native VibeSDD | [openspec-to-vibesdd](../../vibesdd/v1.0.15/skills/openspec-to-vibesdd/SKILL.md) | `org.vibevm.sdd/vibesdd@1.0.15` |
