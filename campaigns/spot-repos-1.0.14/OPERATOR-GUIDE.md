# Spot Repositories — Operator Guide (1.0.14)

## 1. Telegram accounts (`vibe tg`)

All live Telegram access uses a full user session (MTProto, never Bot API), even for public channels.
Credentials (phone number, login code, 2FA password) are entered interactively at the local terminal and never passed as CLI arguments.

- **Log in:** `vibe tg login` (first account automatically becomes `default`; add additional accounts with `vibe tg login --name <alias>`).
- **Inspect accounts:** `vibe tg list` or `vibe tg status --check`.
- **Reassign default atomically:** `vibe tg default <name>` — moves the portable `default` binding without moving sessions/caches or rewriting `registry.toml`. Explicitly pinned `account = "<name>"` entries stay pinned to that account.
- **Rename alias:** `vibe tg rename <old> <new>` — reports affected explicit `[[registry]]` references without silently rewriting `registry.toml`.
- **Logout vs local remove:**
  - `vibe tg logout <name>` revokes the session on Telegram and deletes local profile/session/cache (requires online access; refuses under `--offline`).
  - `vibe tg remove <name>` deletes ONLY local profile/session/cache without contacting Telegram and explicitly reports that the remote session was NOT revoked.

## 2. Local storage & cache hygiene (`$VIBE_SETTINGS/tg`)

- `private/` (`0o700` dir, `0o600` files): `accounts.toml`, `sessions/<account_id>.session`, `keys/<key_ref>.json`, and optional live API credential override (`app.toml` with `api_id` / `api_hash`, or `VIBE_TG_API_ID` / `VIBE_TG_API_HASH` env vars; built-in default `api_id = 2040` is used when neither override is set).
- `cache/<account_id>/<peer_id>/` (`0o700` dir, `0o600` files): disposable **unencrypted** Spot history and verified package cache. Note that files under `cache/` may be included in local OS backups.
- **Clear cache safely:** `vibe tg cache clear [--account <name>] [--peer <peer_id>]` deletes ONLY `cache/` and never logs out, deletes decryption keys, leaves a group, or contacts Telegram.

## 3. Creating, importing & sharing access

- **Create:** Creates a Telegram channel/group, generates a 32-byte symmetric key and `repo_id`, uploads and verifies the initial generation-0 empty `META` PNG, writes `[vibe-spot:v1 ...]` into the chat `about` (preserving existing description text), enrolls a secret-free `[[registry]]` entry using `spot-ref://telegram/<repo_id>` and `key_ref`, and optionally exports a `0o600` `vibe-spot-access/1` file.
- **Resume after partial failure:** If a failure happens after peer creation, retrying with the same operation ID resumes on the existing chat without creating a duplicate chat.
- **Import:** Validates the `vibe-spot-access/1` file before writing any local state, connects to the peer (with join consent for private invites), verifies the live `META` head, and stores keys strictly under `private/keys/`. Never puts keys, private invites, sessions, or per-account message IDs into `registry.toml`, `vibe.lock`, logs, or diagnostics.

## 4. Key rotation & invite revocation

- Rotating or revoking a Telegram invite link does **not** rotate the repository decryption key.
- Rotating the repository decryption key requires generating a new 32-byte key, re-publishing future packages and `META` under the new key, and explicitly exporting and distributing a new `vibe-spot-access/1` file to authorized readers.
- Key rotation and invite revocation cannot revoke copies that readers have already downloaded locally.

## 5. Publication, recovery & safe deletion

- **Publication order:** pack & verify in staging -> upload PNG parts as lossless documents -> verify read-back -> read latest full `META` -> publish new full `META` -> update ONLY the `[vibe-spot:v1 ...]` head pointer in `about` -> verify read-back.
- **Permissions:** Only Telegram decides per-operation permissions (`send_document`, `edit_peer_about`, `delete_messages`, `delete_peer`). If parts upload succeeds but `about` edit is denied, Vibe reports `SentNotIndexed` with the exact sent message IDs without deleting messages or corrupting the previous head.
- **Timeouts & concurrent writers:** Secret-free local receipts reconcile `TimeoutAfterWrite` from Telegram history without duplicate sends; disjoint concurrent publications rebase cleanly onto the fresh full `META`, while conflicting content at the same coordinate fails closed.
- **Three distinct removal levels:**
  1. **Local forget (`vibe tg spot forget <name>`):** Removes ONLY the local `[[registry]]` entry; zero Telegram traffic.
  2. **Disable Spot on shared chat:** Strips ONLY the confirmed `[vibe-spot:v1 ...]` marker from `about`, retaining unrelated bio text, all chat messages, and the chat itself.
  3. **Delete remote chat:** Separately labelled destructive action requiring exact confirmation of the target `peer_id`; Telegram permission refusal is never treated as success.

## 6. Live Telegram Acceptance Checklist (`S24`)

Run only after Stage 1 mock tests and Stage 2 live `grammers`/MTProto wiring are green:
1. Prepare a disposable `$VIBE_SETTINGS` directory (uses built-in default Telegram API credentials unless overridden via `VIBE_TG_API_ID` / `VIBE_TG_API_HASH` or `$VIBE_SETTINGS/tg/private/app.toml`; never commit sessions, personal overrides, or transcripts).
2. Log in Account A and Account B via `vibe tg login` (covering code + 2FA).
3. Test separately on: (a) a public channel, (b) a private channel (with invite join), (c) a supergroup, and (d) a basic group (confirming two-reader resolution with distinct per-account message IDs).
4. Account A creates a Spot repo, publishes packages (including >20 chatter posts to test `depth = 20` vs `depth = 0`), and exports a `0o600` access file.
5. Verify an ordinary Telegram viewer displays the PNG cover cleanly as an original file/document (not recompressed photo).
6. Account B imports the access file, inspects default `depth = 20`, sets `depth = 0`, installs the older out-of-window package, and verifies matching `content_sha256`.
7. Remove a package from the index and verify unrelated chat posts remain intact.
8. Run `bash tools/self-check.sh` and record actual coverage and any live limitations without retaining real secrets.
