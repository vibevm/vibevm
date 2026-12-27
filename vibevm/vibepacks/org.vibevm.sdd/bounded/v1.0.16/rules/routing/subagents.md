# Subagent driver (`group-routing-driver/1`)

Use [DRIVER-CONTRACT.md](DRIVER-CONTRACT.md) for resolution and authority. A lead needs a stable address and mutually readable artifact storage; if either is unavailable, stop.

1. **`resolve_peers`** — Bind an existing `conversationId` to exactly one declared lead, repo root and branch. For a requested new lead, use scoped `invoke_subagent` with its approved role and repo perimeter; bind the returned `conversationId` before delivering work. Do not start a lead as speculative discovery. Exclude self by handle, session ID or canonical root, and reject ambiguous or missing bindings. Group a lead's explicitly declared extra repos under its one identity.
2. **`deliver`** — Use `send_message` to the bound conversation with wake mode, subject token, group, checkpoint, revision, disk file reference and SHA-256. The recipient checks exact bytes before consumption; a path inaccessible to either side or a digest mismatch stops the edge. Retain the message ID. Do not inline payloads or credentials.
3. **`reply_once`** — Thread one reply to the request ID with a file reference and SHA-256. Keep silence on `Re:` and acknowledgements. Stop at two messages total per edge/checkpoint/revision; use reactive wait for completion or a new request, never a polling loop.
4. **`probe_peer`** — Check the bound conversation's lifecycle state once when needed; unknown or ended means `unreachable`. Do not replace it or reroute silently.
5. **`authority_boundary`** — Human Owner Gates occur only in the hub conversation. Subagent reports are evidence, not decisions. Accept `SYNC-GATE-APPROVED` only from the pinned hub conversation for the approved choices and declared repo scope. Preserve each repo's own authorization requirements.
6. **`provision`** (optional) — Scoped `invoke_subagent` for a member the owner confirmed, as in `resolve_peers`. The subagent shares the hub's process, so a checker started this way must not receive the maker's context.
7. **`activity`** (optional) — The bound conversation's lifecycle state, read once when needed. Unknown or ended means `unknown`.
