# WTF-03 — Unified `vibe agent` / `vibe wt agent` `+child`, `+wt --child`, `--no-stash` & Family Lease Integration

Outcome: Both `vibe agent` and `vibe wt agent` (and `vwt agent`) support `+child`, `+child <name>`, `+child=<name>`, `+wt --child`, `--no-stash`, and `+no-stash` in a single unified parser (`request.rs` + `worktree_mods.rs`), emit pure `--dry-run --json` with `parent_worktree` and `transfer_dirty` (zero mutations/audit/locks/family store creation), wire protected host hydration + `finalize_pending_child` / `mark_pending_child_partial`, pin family parent identity/branch/OID AND parent's own parent edge in `WorktreeLease` (revalidating before `+ask`/`+merge`/`+merge/force`, passing `expected_target_oid` into `MergeOptions`, and failing closed on parent drift or acquired grandchildren), preserve inherited dirty state on plain `+remove`, and pass `mcp_inventory`, recursive help checks, `cli_wt_family` integration witnesses, and the 3-way compile gate.
Write:   `crates/vibe-cli/src/cli/wt.rs`, `crates/vibe-cli/src/cli/mcp_inventory_tests.rs`, `crates/vibe-cli/src/commands/agent/launch/**`, `crates/vibe-cli/src/commands/wt/**`, `crates/vibe-cli/tests/cli_wt_family.rs`, `crates/vibe-cli/tests/cli_wt_agent_lifecycle.rs`, `crates/vibe-cli/tests/cli_wt_parity.rs`
Check:   `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe mcp_inventory && bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe wtf_ && bash tools/cargo-test-ran.sh -p vibe-cli --test cli_wt_family wtf_ && cargo test -p vibe-cli --test cli_wt_family --test cli_wt_agent_lifecycle --test cli_wt_agent --test cli_wt_parity && cargo check -p vibe-wt && cargo check -p vibe-wt --no-default-features && cargo check -p vibe-cli --bin vibe`
State:   accepted ac3f06847, packets 1/6, failed checks 0/2
Note:    Depends on: WTF-02b. Spec: `spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY`. Keep every modified/new production `src/**` file and `tests/cli_wt_family.rs` strictly `< 600` lines!

## Required Implementation Details (Post-Gate F)
1. **Unified Child Modifier Grammar (`request.rs` header allowlist + `worktree_mods.rs`):**
   - Support `+child`, `+child <literal>`, `+child=<literal>` AND `+wt --child`, `+wt <literal> --child`, `+wt=<literal> --child` (`--child` is a pure boolean flag, NOT a name consumer: `+wt --child fix` → auto child + native arg `"fix"`; `+child fix` → named child `"fix"`; `+child -- fix` → auto child + native arg `"fix"`).
   - Support `--no-stash` and `+no-stash` (once, valid ONLY with child mode).
   - Reject conflicts: `--child` without `+wt`, `+wt +child`, `+wtui`/`--worktree` + child, duplicate flags, `--no-stash` without child, unknown `+` modifiers (including `+wt/child`).
   - Add unit tests (`--bin vibe wtf_`) covering all valid/invalid child modifier combinations and `--` boundary preservation.
2. **Pure `--dry-run --json` (`preview.rs` + `commands/wt/agent.rs`):**
   - Set `worktree_target` to `"create-child-auto"` / `"create-child-named"`, `target_dir: null`, `source_kind: "pending"`.
   - Add `parent_worktree: { id, path, branch, oid } | null` and `transfer_dirty: true | false | null` (`null` for non-child). Zero repo mutations, zero `family.json`, zero `family.lock`, zero audit file writes!
3. **Family Lease, Protected Host Hydration & Post-Exit Safety (`commands/wt/agent.rs` + `worktree_exit.rs`):**
   - Acquire child via `vibe_wt::run_switch` with `child: true, no_stash, require_new_branch: true, defer_family_publish: true`; run host hydration respecting `report.protected_paths` (never overwriting transferred/deleted files!), then call `finalize_pending_child` (or `mark_pending_child_partial` on host failure without launching the agent!).
   - Pin `parent_family_id`, `parent_parent_id` (the parent's own parent edge!), `child_family_id`, `launch_base_branch` (verified parent branch), and `launch_base_oid` (verified parent OID) on `WorktreeLease`.
   - Before `+ask` / `+merge` / `+merge/force`: revalidate live child identity, live parent ID, branch, child→parent edge, AND parent's own parent edge (`parent_parent_id`)! If parent was deleted, detached, or reparented during the run, retain child cleanly even under `+ask` and `+merge/force` (NEVER silently retarget to `main`!). Pass `expected_target_oid: Some(launch_base_oid)` into `MergeOptions` for plain `+merge`!
   - Never recursively remove grandchildren on post-exit cleanup (if child gained living children during the run, retain with clear diagnostic!).
   - Plain `+remove` keeps full dirt protection: an idle exit-0 child carrying inherited dirty files MUST be retained, while a clean `--no-stash` child is removed cleanly!
4. **Help, Inventory & Bounded Witness Tests (`crates/vibe-cli/tests/cli_wt_family.rs`, `< 550` lines, `wtf_` prefix):**
   - Verify `mcp_inventory` and recursive `wt` help tests pass with `WtCommand::Family`.
   - `wtf_agent_child_dry_run_json_is_pure_and_reports_parent_and_transfer_policy` (verifies both `vibe agent` and `vibe wt agent`, and asserts pristine repo creates ZERO `family.json`, `family.lock`, or audit files!)
   - `wtf_agent_child_transfers_dirty_state_and_plain_remove_retains_inherited_dirt` (tests both `vibe agent` and `vibe wt agent` with staged/unstaged/untracked dirt; asserts child retained intact on exit-0 plain `+remove`!)
   - `wtf_agent_child_no_stash_is_clean_and_merges_into_linked_parent`
   - `wtf_agent_child_lease_fails_closed_when_parent_reparented_or_detached` (covers parent deletion, detachment, AND parent reparenting under `+ask` and `+merge/force`, asserting unchanged refs/paths!)
   - `wtf_post_exit_retains_grandchildren_and_removes_clean_leaf`
