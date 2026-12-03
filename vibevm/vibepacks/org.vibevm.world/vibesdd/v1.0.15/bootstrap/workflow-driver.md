# Run the driver without a skill loader

Work from the consumer root (the directory with `vibe.toml`). Cursor, Antigravity and Claude Desktop can use the CLI directly; no skill projection or MCP registration is required.

1. Check `vibe workflow --help` and the help for the verbs you need on the running binary. If a verb is absent, name the unsupported verb, request a capable binary and stop before creating state. A package version is not a capability check.
2. Run `vibe workflow diagnose` and check support for the intended track before starting. If the track is unavailable, return `WF-UNSUPPORTED-TRACK`, naming the track and missing capability. Do not initialize a partial workflow.
3. Run `vibe workflow start` for the supported track, supplying the arguments required by its help. Use the returned workflow identity for `vibe workflow status`, then `vibe workflow next`. Return the executable prompt or the refusal as received.
4. On `awaiting-owner`, surface the decision sheet and wait for the required input. Record the decision with `vibe workflow decide` under the selected control level. Do not loop on `next` or claim acceptance.
