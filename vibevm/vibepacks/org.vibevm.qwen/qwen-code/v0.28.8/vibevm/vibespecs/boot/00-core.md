# Qwen Code concrete application package

This is `org.vibevm.qwen/qwen-code@0.28.8`, a Vibe packaging-only revision
of supplier Qwen Code **0.28.7**. It is not a template and does not declare a
produced-version domain. All supplier URLs and SHA-256 digests remain pinned
to upstream 0.28.7; the package contains no supplier binaries.

Five targets remain: Linux glibc x86_64/aarch64, macOS x86_64/aarch64, and
Windows x86_64. Every option downloads one verified standalone archive and
strips its `qwen-code/` payload root. Linux and macOS retain upstream's
`bin/qwen` shim. Windows declares an owned result, extracts the 75,816,170-byte
ZIP, then copies the package-owned `qwen-standalone-bootstrap.cjs` adapter to
`vibe-qwen-standalone.cjs`. Its launcher runs `$app_root/node/node.exe`
directly with that adapter; user arguments never pass through a shell.
The adapter validates the owned shim and JavaScript entry, sets
`QWEN_CODE_LAUNCHER_PATH` to `bin/qwen.cmd` without executing it, preserves
literal argv, and imports `lib/cli-entry.js` in the bundled Node process.
The bundled Node is not exposed globally or placed on PATH.

The supplier ZIP's paths, SHA-256 and size were inspected without extracting
or executing supplier code. An authored synthetic entry tests the adapter's
argument, exit/error and no-child-process contracts; this is not native
Windows execution, supplier-runtime qualification, or a new prompt-carrier
verification. Do not infer those results from manifest admission.

Published concrete `0.28.7` and template `0.0.2` are immutable. The old template
and its historical domain remain unchanged; `0.28.8` is available as a new
concrete package, not through that template's rendering. No template `0.0.3`
is introduced. Future changes require a new unpublished package identity;
never overwrite an existing tag or silently change locked rendered bytes.
Read `vibe.toml` and the current README introduction before changing this slot.
Do not add a generator or alter the resolver for this packaging change.

Exclude unrelated supplier products: OpenTUI preview archives, managed-agent
server JARs and loose `cli.js`. Supplier licensing remains Apache-2.0 and
package-owned files remain UPL-1.0 as recorded in README.md.

## Historical prompt-carrier context — not reverified for this packaging revision

The retained context below records earlier version-specific measurements.
It does not establish current carrier qualification for upstream 0.28.7 or
this packaging revision and grants no permission to raise verification gates.

## The system prompt, and why this package still carries no prompt text

Vibe can put a project's boot lane in a coding agent's **system prompt**, so
the provider caches it once instead of the agent re-reading files with tools in
every session (PROP-076). A harness needs a slot that is additive, file-based,
per-launch and not inherited by subagents; a harness whose only subagent-safe
slot *replaces* its own prompt can only be served by supplying that prompt in
front of ours, as versioned data with provenance — which is what
`org.vibevm.opencode/opencode` carries in `prompt-bases/<version>/`.

**Qwen Code is in the `launch` tier as of 2026-11-11, and this package carries
no prompt text — by construction, not by omission.** The carrier is
`QWEN_SYSTEM_IDENTITY_MD`, a path to a file that replaces the base prompt's
**first paragraph** — its one identity sentence — and nothing else; Qwen Code's
own tests pin that scope, and a subagent never enters the path that reads it.
So the only fact a launcher must supply is that sentence, and a sentence that
depends on just the interaction mode and the output style can be **sampled at
launch** from the installed program's own `getCoreSystemPrompt`. Nothing is
vendored, no digest of anyone's prose is recorded, and nothing goes stale at an
upgrade: **there is no `prompt-bases/` here and there never will be.**

The other two slots stay closed. `--append-system-prompt` is additive and
subagent-safe and takes the instructions as **text**, where a 200 KB lane is
`E2BIG` at `execve` before the program starts. `QWEN_SYSTEM_MD` is file-based
and subagent-safe and **replaces** the whole base prompt — and the prompt it
replaces is a function of the **session's shape** rather than of the version:
13,856 bytes headless against 18,451 interactive on 0.27.2 under identical
probe flags, with a probe that has no terminal always being the headless one.
A launcher cannot know which copy a launch needs, and the wrong copy silently
swaps the harness's own instructions. The context layer is additive and reaches
every subagent, so it is out on worker exclusion.

**If you are packaging a new version, the one thing to re-verify is the
carrier's scope**, because vibe gates it on one version at a time: does
`QWEN_SYSTEM_IDENTITY_MD` still replace exactly the first paragraph, and is it
still read? The runbook is in `README.md` — `qwen-identity-prove.sh` in both
session shapes, then the live check, then raise `QWEN_VERIFIED_VERSION`. The
places that decide it are `resolveCoreIdentityOverride`,
`getCoreSystemPrompt` (assembly, and where the override and `isSystemMdActive`
are consumed), `renderSubagentSystemPrompt` (whether a child enters that path —
it did not on 0.27.2), and the interaction-mode branch those read. Note that
`QWEN_SYSTEM_MD` disables the user's `general.outputStyle`, and that the
shipped carrier cannot see a style configured there at all.

The full version of this, with the measurements and the OpenCode runbook
pointer, is the *Why vibe cares about Qwen Code's system prompt* section of
`README.md`.
