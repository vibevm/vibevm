# Preview classic OpenSpec setup

Ask which project, which project-local loader, and which workflows the user wants. Record the absolute project root and exact loader destination. Do not infer either from the nearest configuration file. This is a read-only preflight; do not run setup to find out what it changes.

1. Resolve the local `openspec` executable, following its launcher to the installed package manifest and bin entry. Verify package identity (`@fission-ai/openspec`); a command of the same name on PATH is insufficient. Identify the Node runtime used by that launcher and inspect `node --version` (minimum stable release 22.20.0). Only with a trusted launcher and supported runtime, check `openspec --version` using that exact executable; require 2.3.0.
2. From the pinned tool's local help and installed configuration, verify that it supports the selected loader and can deliver precisely this selection at project scope without changing a global profile. Inspect the effective workflow selection, including any implied workflows. “Workflows only” describes the picker, not an all-workflows preset. Legacy `opsx-*` aliases are off by default; do not add them in this setup.
3. Enumerate *all* would-be writes: initialization under `openspec/`, shared skill sources, loader entries, links and any other generated files. For every path inspect its ancestors, the directory entry itself (without following links), and any resolved symlink target. Check the real destination against the agreed project and owner, including when multiple loader paths alias one shared source. A matching name is not proof of ownership. Accept only vacant destinations below verified parents or existing entries demonstrably managed by this upstream installation for this project. A dangling link is occupied. Stop if contents have local edits the tool would overwrite, the final path escapes scope, or ownership cannot be established.

Use the first applicable decision below. At a stop, report the observed evidence, which prerequisite failed and **no writes made**. Never download a replacement or edit a global profile to fix a refusal. If the owner wants Vibe to install the pinned CLI separately before retrying, they can run `vibe install -g org.vibevm.openspec/openspec-cli@=2.3.0`.

| Check | Required evidence | If missing or different |
| --- | --- | --- |
| Project and destination | unambiguous | Stop: ask for one exact project and loader destination. |
| Local CLI | present | Stop: report missing local CLI; no download or installation. |
| Package identity | @fission-ai/openspec | Stop: report the resolved launcher and missing package evidence; do not execute it. |
| Node version | >=22.20.0 | Stop: report the unsupported or unknown runtime. |
| CLI version | 2.3.0 | Stop: report the required and observed OpenSpec versions. |
| Loader capability | project-local delivery | Stop: report the loader and missing project-scope capability. |
| Target ownership | vacant or verified upstream | Stop: report the colliding path, link target if any, and ownership evidence; preserve existing bytes. |

When every row passes, preview the upstream writes and await explicit user approval.

For the preview, show the upstream-owned `openspec` router once for a nonempty selection, and the actual `openspec-*` entry for each effective workflow (for example `openspec-propose`). With an empty selection do not promise a router. Show logical and resolved paths, owner, and create/update/unchanged for each entry. Keep the Vibe-owned `openspec-classic-setup` outside that write set. Show the proposed invocation of the verified executable (check its local `init --help` for project and loader arguments), working directory, selections and other files it would touch. If any effects are unknown or require a global profile change, stop instead of proposing a command.

A preview is not execution. Only after explicit user approval of these paths and selections, recheck executable identity, destinations and ownership. If anything drifted, stop for a new preview. Otherwise use the existing external tool, report its exit status and compare observed paths against the preview. On uninstall remove only the Vibe-owned setup projection; never remove upstream-owned files or the authored `openspec/` tree.
