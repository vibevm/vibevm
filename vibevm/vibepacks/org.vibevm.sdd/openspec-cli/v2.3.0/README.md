# OpenSpec CLI (`org.vibevm.sdd/openspec-cli@2.3.0`)

Installs the pinned upstream `@fission-ai/openspec@2.3.0` CLI (`openspec`) into an isolated Vibe application root and exposes the `openspec` command on Vibe's app `PATH`.

## Install

```sh
vibe install -g openspec-cli
# or pinned explicitly:
vibe install -g org.vibevm.sdd/openspec-cli@=2.3.0
```

## Pairing with flow packages

- Classic setup discovery: `flow:org.vibevm.sdd/openspec@=1.0.15`
- Enhanced OpenSpec flow: `flow:org.vibevm.sdd/vibeopenspec@=1.0.15`

## Which package do I want?

| Package | Kind | Install / pin | Purpose |
| --- | --- | --- | --- |
| `openspec-cli` | `app` | `vibe install -g org.vibevm.sdd/openspec-cli@=2.3.0` | Isolated upstream `@fission-ai/openspec` 2.3.0 CLI on Vibe's app `PATH`. |
| `openspec` | `flow` | `flow:org.vibevm.sdd/openspec@=1.0.15` | Read-only classic OpenSpec setup discovery and write preview. |
| `vibeopenspec` | `flow` | `flow:org.vibevm.sdd/vibeopenspec@=1.0.15` | Enhanced OpenSpec flow (`vos` / `vos-*`) with project bindings and checks. |
| `vibesdd` | `flow` | `flow:org.vibevm.sdd/vibesdd@=1.0.15` | Native VibeSDD workflow and reviewed graduation from OpenSpec. |
