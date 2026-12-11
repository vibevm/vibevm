# Worker Packet — Wave 3c (`RPP-06`: Live Telegram `CheckChatInvite` Flood-Wait Retry & Single-Pass Global Install Resolution)

`##subagent-quiet-clause` — Do NOT run the full 145k session boot lane. Read ONLY this packet, `crates/vibe-registry/src/spot/transport/{grammers_peers.rs,grammers.rs,flood.rs}`, `crates/vibe-registry/src/multi_registry_resolver/spot_source.rs`, `crates/vibe-registry/src/vibepkg.rs`, `crates/vibe-cli/src/commands/{global_mcp_dispatch.rs,personal.rs,remap/packages.rs,remap/packages/selection.rs}`, and `crates/vibe-cli/tests/{cli_remap_packages.rs,cli_repo_packages_and_vibepkg.rs}`.

## Context (Live Telegram E2E Finding)
During live Telegram E2E testing (`vibe install -g arcade-vault-repo-1.0.0.vibepkg` immediately followed by `vibe install -g org.arcade/mini-steam`), two interacting issues caused a transient `FLOOD_WAIT` failure on `arcade-vault`:
1. `global_mcp_dispatch::run_install` ran `remap::claims_install_with_progress` (opening `SpotCatalogClient` via `messages::CheckChatInvite` and downloading `org.arcade/mini-steam@1.0.0`), discarded the resolver and candidate when `kind == App`, and 1ms later `personal::automatic_install` opened a second `SpotCatalogClient` (triggering a 3rd `messages::CheckChatInvite` within ~4 seconds and downloading the package again).
2. In `crates/vibe-registry/src/spot/transport/grammers_peers.rs`, `check_or_join_invite_live` invoked read-only `tl::functions::messages::CheckChatInvite` (and `fetch_live_peer_info`, plus `resolve_public_peer_live`) WITHOUT `super::flood::retry_flood_wait_async`, unlike `get_peer_info` / `iter_messages` / `download_document` — so Telegram's short `FLOOD_WAIT_3` on `CheckChatInvite` aborted immediately instead of waiting and succeeding.

## Worktree & Branch
- Worktree: `/data/orca/workspaces/vibevm/vibevm-builder-6`
- Branch: `rpp/RPP-06` (checked out from `main`).

## Authorized Write Area
- `crates/vibe-registry/src/spot/transport/grammers_peers.rs`
- `crates/vibe-registry/src/multi_registry_resolver/spot_source.rs`
- `crates/vibe-registry/src/vibepkg.rs`
- `crates/vibe-cli/src/commands/global_mcp_dispatch.rs`
- `crates/vibe-cli/src/commands/remap/packages.rs`
- `crates/vibe-cli/src/commands/remap/packages/selection.rs`
- `crates/vibe-cli/src/commands/personal.rs` (currently 582 lines — MUST remain strictly `< 600` physical lines; extract a small helper module if adding lines!)
- `crates/vibe-cli/tests/cli_repo_packages_and_vibepkg.rs` (add a regression witness verifying `vibe install -g <group>/<name>` against a mock Spot registry calls `check_or_join_invite` at most ONCE, not twice!)

## Exact Deliverables
1. **Flood-Wait Retry on Read-Only Peer / Invite Checks (`grammers_peers.rs`, `spot_source.rs`):**
   - Wrap the read-only `tl::functions::messages::CheckChatInvite` invocation and `fetch_live_peer_info` inside `check_or_join_invite_live` (NOT the mutating `ImportChatInvite` when `join == true`), as well as `resolve_public_peer_live`, in `super::flood::retry_flood_wait_async`.
   - In `spot_source.rs:126`, preserve a safe, secret-free `FloodWait { seconds }` reason if `SpotCatalogClient::open` still hits a `> 60s` flood-wait cap (never interpolating invite URLs or keys).
2. **Eliminate Double Spot Resolution/Download on `vibe install -g <pkg>`:**
   - Avoid opening a separate throwaway `InstallResolver` / `SpotCatalogClient` in `remap::claims_install_with_progress` followed by a second `InstallResolver` / `SpotCatalogClient` in `personal::automatic_install` for non-remap packages! Either pass/reuse the preflighted resolver/candidates across the remap-vs-personal/app boundary (when compatible) or unify remap candidate dispatch cleanly while preserving 100% of `cli_remap_packages` behavior (including `--plan-only` refusal, `--stop-file` refusal, `--on-missing-command` refusal, `--write-version-file` refusal, and fallback error envelopes when a package does not exist).
   - Add an integration test in `crates/vibe-cli/tests/cli_repo_packages_and_vibepkg.rs` asserting that `vibe install -g org.arcade/mini-steam` from an encrypted mock Spot registry resolves and installs cleanly with a single Spot catalog open (no duplicate `CheckChatInvite` probe).
3. **Clean Windows Unused-Import Warning (`crates/vibe-registry/src/vibepkg.rs:11`):**
   - Scope `std::io::Write` cleanly so `cargo check --locked --target x86_64-pc-windows-gnu -p vibe-registry` produces 0 warnings in `vibepkg.rs`.

## Mandatory Gates Before `worker_done`
1. `rustfmt --check --edition 2024` on all touched `.rs` files, and `wc -l` strictly `< 600` on each!
2. `TMPDIR=/tmp cargo test --locked -p vibe-cli --test cli_remap_packages --test cli_repo_packages_and_vibepkg --test cli_external_package_providers`
3. `TMPDIR=/tmp cargo check --locked --target x86_64-pc-windows-gnu -p vibe-cli --bin vibe`
4. `TMPDIR=/tmp cargo run --locked -p xtask -- fs-guard check` (0 stale, 0 violations) and `TMPDIR=/tmp cargo run --locked -p xtask -- conform check` (0 new).
5. Commit cleanly on `rpp/RPP-06` (`fix(spot,cli): retry CheckChatInvite flood-waits and avoid duplicate global Spot opens`), ZERO AI attribution, NO `git push`, and call `orca orchestration worker_done`.
