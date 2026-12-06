# Spec Kit CLI (`org.vibevm.sdd/specify-cli@1.4.8`)

Installs the pinned upstream GitHub Spec Kit `1.4.8` CLI (`specify`) into an isolated Python virtual environment managed by Vibe and exposes the `specify` command on Vibe's app `PATH`.

## Install

```sh
vibe install -g specify-cli
# or pinned explicitly:
vibe install -g org.vibevm.sdd/specify-cli@=1.4.8
```

## Pairing with flow packages

- Classic setup discovery: `flow:org.vibevm.sdd/speckit@=1.0.15`
- Enhanced feature-evidence flow: `flow:org.vibevm.sdd/vibespeckit@=1.0.15`

## Which package do I want?

| Package | Kind | Install / pin | Purpose |
| --- | --- | --- | --- |
| `specify-cli` | `app` | `vibe install -g org.vibevm.sdd/specify-cli@=1.4.8` | Isolated upstream GitHub Spec Kit `1.4.8` CLI (`specify`) on Vibe's app `PATH`. |
| `speckit` | `flow` | `flow:org.vibevm.sdd/speckit@=1.0.15` | Read-only classic Spec Kit discovery without touching the upstream checkout. |
| `vibespeckit` | `flow` | `flow:org.vibevm.sdd/vibespeckit@=1.0.15` | Enhanced Spec Kit feature-evidence flow (`vsk` / `vsk-*`) and optional role guidance. |
| `vibesdd` | `flow` | `flow:org.vibevm.sdd/vibesdd@=1.0.15` | Native VibeSDD workflow and reviewed graduation from Spec Kit. |
