##subagent-quiet-clause

# Entry VWT2-06 — 8 Set-Associative Disk Caches, Progressive `list`, `statusline` (B9) & 5 Forges incl. GitVerse (B8)

**Wave:** W2 (depends on W1 `VWT2-03`)  
**Branch:** `vwt2/VWT2-06`  
**Owned Write Surface (strict):**
- `crates/vibe-wt/src/cache/**`
- `crates/vibe-wt/src/forge/**`
- `crates/vibe-wt/src/list/**`
- Unit/integration tests under `crates/vibe-wt/tests/cache_list_forge.rs`

## Files to Read
1. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/CONTRACT.md` (§1, §2 B8/B9)
2. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/audit/raw/scout-3-scale-forges-vibesdd.md` (§B8, §B9)
3. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/audit/raw/cold-skeptic.md` (§1, §2, §5 Secrets)
4. `crates/vibe-wt/src/{ops_inspect.rs,git/mod.rs,env.rs,error.rs,display/**,slots.rs}`

## Deliverables
1. **B9-Cache — Lock-Free Set-Associative Atomic Cache (`crates/vibe-wt/src/cache/{mod,store,keys,snapshot}.rs`):**
   - Layout: `<git-common-dir>/vwt/cache/v1/{kind}/{bucket:02x}/{way:02}.json` — 256 buckets × 8 ways × 8 families = **16,384 data files HARD CAP**, PLUS a strictly bounded 256-slot statusline table (`<common>/vwt/cache/v1/statusline/{bucket:02x}.json`, storing full canonical worktree identity digest inside each slot so collisions return a clean miss rather than wrong data!), max 2 temp slots per bucket, zero per-put directory sweeps, atomic same-directory exclusive temp + rename replace. Add a churn test asserting total on-disk files remain strictly bounded under >1,500 distinct worktree hashes!
   - Define and read a clean, documented JSON schema for the per-worktree hook-index badge file (`<common>/vwt/hooks/index.json` with missing/unknown fallback) tested via fixtures (do NOT import internal Rust types from `VWT2-05` during W2!).
   - 8 Families: `merge-tree-conflicts`, `is-ancestor`, `has-added-changes`, `same-tree`, `ahead-behind`, `diffstat`, `ci-status` (60s jittered TTL + 10m stale display), `disk-usage` (15m TTL + 24h stale display, opt-in `--disk`, bounded no-follow same-volume walk).
2. **B9-List & Statusline (`crates/vibe-wt/src/list/{mod,collect,render,statusline}.rs`):**
   - Progressive TTY renderer: immediate cached/skeleton viewport frame; bounded worker pool (`min(cpu, 8)` local git, ≤2 remote/host, 1 disk walker/volume), prioritized visible rows, ≤10 Hz coalesced redraws, sanitized terminal control chars, clean `Ctrl-C` partial result + cursor restore.
   - **Live Status & Stall Explainer Banner:** `412/1538 rows · 8 busy · git status feat-x 3.2s · cache 390/412 · 54 queued · disk off`.
   - Scale controls: `--limit N`, `--sort <branch|recent|size|dirty>`, `--stale <dur>`, `--only-dirty`, `--only-merged`, `--disk` (separating logical bytes vs allocated blocks vs unknown reclaimable), `--ci`. Preserve single complete JSON document for `--json`.
   - **`statusline --format <ansi|plain|json|tmux>`:** Strictly **cache-only** single fixed-slot snapshot read (0 git spawns, 0 HTTP, 0 `du`, 0 lock waits, 0 refresh spawns on miss; honest `unknown`/age on miss; escapes tmux `#` and ANSI controls).
3. **B8 — 5-Forge Abstraction Including Native GitVerse (`crates/vibe-wt/src/forge/{mod,transport,github,gitlab,gitverse,gitea,azure}.rs`):**
   - `pub trait HttpTransport: Send + Sync` injectable by embedded `vibe wt` (`vibe-net` corporate proxy/CA) with default `ReqwestTransport` behind `#[cfg(feature = "forge-http")]` (OS native roots + standard proxy env; honors `--offline` BEFORE any credential or network lookup!).
   - 5 Providers implementing `ForgeProvider`:
     - **GitHub / GHE:** `gh` CLI primary + REST (`GITHUB_TOKEN`), `pr:N`, `/owner/repo/pull/N`.
     - **GitLab / self-hosted:** `glab` CLI primary + REST (`GITLAB_TOKEN`), `mr:N`, `/<ns>/<repo>/-/merge_requests/N`.
     - **GitVerse (`gitverse.ru` + configurable self-hosted `api_url`):** Native REST client (`https://api.gitverse.ru`, `Authorization: Bearer <GITVERSE_TOKEN>` via `env::resolve_forge_token` non-`Debug` `SecretToken`, `Accept: application/vnd.gitverse.object+json;version=1` & `version=latest` for Actions), parsing `https://gitverse.ru/{owner}/{repo}/pulls/{number}` (**plural `/pulls/`!**) as well as `pr:N`/`mr:N`. Endpoints: `GET /repos/{owner}/{repo}/pulls/{number}`, `GET /repos/{owner}/{repo}/pulls`, `GET /repos/{owner}/{repo}/actions/workflows/{workflow}/runs`. Fetch plan: try `refs/pull/N/head:refs/remotes/<remote>/pr/N`, fallback to validated `head.repo.clone_url` + `refs/heads/<head.ref>` + OID verification.
     - **Gitea / Forgejo:** `tea` CLI + REST (`GITEA_TOKEN`), `pr:N`, `/owner/repo/pulls/N`.
     - **Azure DevOps:** `az repos pr`, `pr:N`, `/_git/<repo>/pullrequest/N`.
   - Security: strip bearer tokens on cross-origin redirects; reject credential-bearing URLs; canary tests proving tokens NEVER appear in errors, logs, cache keys, or `--json`.

## Mandatory Gates & Constraints
- Every `src/**/*.rs` ≤ 600 lines; zero `.unwrap()`/`.expect()` in non-test `src/`; every `pub` item has a portable compiled doctest; zero `std::env::var` outside `env.rs`.
- Mock HTTP/CLI unit tests covering ALL 5 providers (including GitVerse `/pulls/`, Actions runs, 401/403/429, cross-origin redirect redaction, offline zero-network), 1,500-row cache/list stress tests, and zero-spawn `statusline` test!
- Run: `rustfmt --edition 2024 --check <touched files>`, `cargo test -p vibe-wt` AND `cargo test -p vibe-wt --no-default-features`, `cargo xtask fs-guard`, `cargo xtask conform`. (Skip `specmap`.)
- Commit cleanly on `vwt2/VWT2-06` (zero `Co-authored-by`, do NOT push) and report via `orca orchestration worker-done`.
