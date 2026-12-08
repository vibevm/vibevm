##subagent-quiet-clause

# Entry VWT2-11 — `vibe wt` Host Adapter: Partial-Lock Hydration (A3), `vibe-net` Transport, `--plain`/`recover`/Picker `exec`, & MCP Inventory

**Wave:** W4b (depends on W3 `VWT2-04` and W4a `VWT2-10` — rebased on accepted W1–W4a!)  
**Branch:** `vwt2/VWT2-11`  
**Owned Write Surface (strict):**
- `crates/vibe-cli/src/cli/wt.rs`
- `crates/vibe-cli/src/commands/wt.rs` → may split cleanly into `crates/vibe-cli/src/commands/wt/{mod.rs,net.rs,hydrate.rs}` (staying ≤ 600 LOC/file; no unregistered sibling `wt_net.rs`!)
- Minimal pre-canonicalization startup bypass for `Command::Wt` in `crates/vibe-cli/src/main.rs` (if `main.rs` canonicalizes CWD before dispatching `wt`)
- `crates/vibe-cli/src/cli/mcp_inventory_tests.rs` (preserve W1 `VWT2-02`'s `workflow list` rows; append fine-grained `wt` dispositions!)
- `crates/vibe-cli/tests/cli_wt*.rs`

## Files to Read
1. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/CONTRACT.md` (§1, §2 A3/A5/B2/B7/B8/B11)
2. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/audit/raw/scout-1-storage-display.md` (§A3, §A5, §B2)
3. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/audit/raw/cold-skeptic.md` (§1, §4)
4. `crates/vibe-cli/src/main.rs` (startup CWD canonicalization check!), `crates/vibe-cli/src/cli/wt.rs`, `crates/vibe-cli/src/commands/wt.rs`, `crates/vibe-cli/src/cli/mcp_inventory_tests.rs`
5. `crates/vibe-net/src/lib.rs` (read-only: blocking HTTP client builder honoring corporate proxy + `[proxy] ca_file`)
6. `crates/vibe-wt/src/cli/dispatch.rs` (`HostHooks` & `run_from_args_with_host`) & `crates/vibe-wt/src/forge/transport.rs`

## Deliverables
1. **A3 — Per-Slot Partial-Lock Donor Hydration (`crates/vibe-cli/src/commands/wt.rs`):**
   - Replace raw `Option<Vec<u8>>` equality with typed `vibe.lock` parsing for both target and donor.
   - Index donor rows by `(group, name)`, drive planning strictly from target lock rows, skip in-place packages first, match `(version, content_hash, compatible materialization)`.
   - Compute expected effective format + target overlay hash; reuse verified CAS entry first, else copy/CoW **recorded verified payload only** from donor into private staging (NEVER hardlink mutable donor!).
   - Accumulate all missing/changed slots cleanly without aborting at first miss; emit structured counts + unresolved coordinates + `run vibe install` hint (zero unsolicited network fetch).
   - Migrate remaining `.is_symlink()` checks in `commands/wt.rs` to `vibe_reflink::is_symlink_or_junction` (A5).
2. **`vibe-net` Transport Injection (`crates/vibe-cli/src/commands/wt_net.rs`):**
   - Implement `vibe_wt::forge::HttpTransport` using `vibe-net` so embedded `vibe wt` automatically honors Vibe's corporate proxy, `[proxy] ca_file`, managed `px`, and `--offline` policy (zero raw unproxied `reqwest` fallback!).
3. **Full `vibe wt` Adapter Parity (`crates/vibe-cli/src/cli/wt.rs`, `commands/wt.rs`):**
   - Propagate host `--plain`, `--json`, `--quiet`, `--verbose`, `--offline`, and deleted-CWD recovery cleanly into `vibe-wt` (fix eager CWD canonicalization BEFORE dispatch so deleted-CWD recovery works under `vibe wt` too!).
   - Wire host `Ctrl-E` callback into `vibe wt switch` interactive picker so pressing `Ctrl-E` inside `vibe wt switch` can launch `vibe wt exec <agent>` cleanly!
   - Preserve host `project` hydration envelope on `vibe wt init` / `switch --create`, with zero double spinners.
4. **MCP Inventory & Paired Parity Tests:**
   - Update `crates/vibe-cli/src/cli/mcp_inventory_tests.rs` with explicit dispositions for new visible `wt` leaves (`wt shell install`, `wt shell uninstall`, `wt hooks cancel`, `wt statusline`, `wt step promote`, `wt step relocate`, etc.) — zero unclassified leaves AND zero dead rules!
   - Add paired `vwt` vs `vibe wt` CLI parity & help regression tests (checking `--plain`, `--json`, `--offline`, `--help` zero doctest leak, partial-lock 19/20 donor hydration, and `vibe-net` offline enforcement!).

## Mandatory Gates & Constraints
- Every `src/**/*.rs` ≤ 600 lines; zero `.unwrap()`/`.expect()` in non-test `src/`; include `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");` at the top of any new `crates/vibe-cli/src/commands/wt/*.rs` file so `specmap` finds zero orphans!
- Run: `rustfmt --edition 2024 --check <touched files>`, `cargo test -p vibe-cli --test 'cli_wt*'` (verify nonzero executed cases!), `cargo test -p vibe-cli --bin vibe mcp_inventory` (verify nonzero executed cases — `vibe-cli` has a bin target, not a lib target!), `cargo xtask fs-guard check`, `cargo xtask conform check` (zero NEW findings!). (Skip `specmap`.)
- Commit cleanly on `vwt2/VWT2-11` (zero `Co-authored-by`, do NOT push) and report via `orca orchestration worker-done`.
