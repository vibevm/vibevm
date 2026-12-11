# Run the driver without a skill loader

Work from the consumer root (the directory with `vibe.toml`). For status, run `vibe workflow diagnose`; it reads project evidence without creating a session. For an existing change, follow the [vibe-inspect recipe](../skills/vibe-inspect/references/report.md). Neither inspection needs a track. With skills projected, `/vibe` reads branch status and suggests one next action. Use `/vibe-do` or `/vibe-do-group` for bounded delivery, not a workflow track.

For import or adoption, run `vibe workflow diagnose` first. Once the owner selects a disposition, follow the matching `vibe-workflow-driver` card: [import](../skills/vibe-workflow-driver/references/import.md) or [adopt](../skills/vibe-workflow-driver/references/adopt.md). Do not use the two-argument shortcut for these requests.

To start a track with the shortcut, choose `bridge`, `upgrade` or `deslop` and a stable, nonempty creation key. Reuse that key for the same start. With Bash and Python 3, run:

```sh
bash vibevm/vibedeps/org.vibevm.sdd.vibesdd/1.0.16/bootstrap/workflow-driver.sh bridge bridge-first
```

The helper uses `vibe` unless `VIBE_BIN` names another executable. It checks each required verb on that binary, then runs diagnose and asks start for the track exactly once. Start checks track support before allocating a session. A missing verb or track is a refusal, not an invitation to install a loader or create workflow files by hand.

## Direct CLI (including Cursor, Antigravity and Claude Desktop)

No shell, skill projection or MCP registration is required. Set the working directory to the consumer root for every invocation. Run these five commands separately:

```text
vibe workflow start --help
vibe workflow status --help
vibe workflow next --help
vibe workflow decide --help
vibe workflow diagnose --help
```

Stop at the first missing verb: `Unsupported workflow verb: VERB; use a capable binary.` Do not infer support from package semver. After all checks pass:

1. Run `vibe workflow diagnose`. Stop on error.
2. Run `vibe --json workflow start --track bridge --creation-key bridge-first` once, substituting the selected bridge, upgrade or deslop track and its key. On failure return the original diagnostic; for `WF-UNSUPPORTED-TRACK`, name the track and the required `workflow start --track TRACK` capability. Do not retry another track.
3. Read the nonempty `session_id` string from the successful JSON object. Substitute its value for ID in `vibe workflow status --session ID`, then `vibe workflow next --session ID`. Return the prompt or decision sheet as issued. Stop if a command fails. Do not loop or acknowledge anything automatically.

POSIX shell equivalent after the five capability checks:

```sh
vibe workflow diagnose || exit 1
START=$(vibe --json workflow start --track bridge --creation-key bridge-first) || { printf '%s\n' "$START" >&2; exit 1; }
SESSION=$(printf '%s\n' "$START" | python3 -c 'import json,sys; print(json.load(sys.stdin)["session_id"])') || exit 1
vibe workflow status --session "$SESSION" || exit 1
vibe workflow next --session "$SESSION"
```

## Operator only: decision or evidence

On `awaiting-owner`, read `STEP`, issued generation `GEN` and effect digest `DIGEST` from the decision sheet/current issuance. `PROOF` is the actual independent signature file. Do not ACK a pause. Only an operator with that proof submits the decision:

```sh
vibe workflow decide --session "$SESSION" --step "$STEP" --issued-generation "$GEN" --actor human --confirm-digest "$DIGEST" --proof "$PROOF"
```

For an issued evidence prompt, `ACK_STEP` is its step, `ACK_GEN` its original issued generation, and `EVIDENCE` the exact retained evidence file. To acknowledge that prompt:

```sh
vibe workflow next --session "$SESSION" --ack "$ACK_STEP" --issued-generation "$ACK_GEN" --evidence "$EVIDENCE"
```

If the ACK output is lost, retry that last command unchanged, including identical evidence bytes. There is no request-ID flag. Read-only `vibe workflow next --session "$SESSION"` fetches the committed prompt.
