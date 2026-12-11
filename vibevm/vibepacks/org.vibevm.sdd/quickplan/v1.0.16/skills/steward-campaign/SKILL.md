---
name: steward-campaign
description: Start, switch, extend or close a branch-bound campaign and record accepted slice commits.
---

Use this card as the owner-facing coordinator. Keep the plan in the selected steward context; workers never discover it. Resolve the common, goal and tree scripts in this locked quickplan slot before switching directories. Commands below name scripts relative to their packaged skill siblings; invoke their absolute paths with the indicated checkout as working directory.

**start / new.** Identify the trunk branch (examples use `main`) and its clean checkout. Before binding the first campaign, run `python3 -B ../steward-common/scripts/resolve_context.py` on trunk. Inspect the returned binding: a sole branch context is not a trunk default. If there is no trunk default, create a fresh UUID context directory under the steward home and run `python3 -B ../steward-common/scripts/bind_context.py --context <steward-home>/contexts/<trunk-uuid> --repo <main-root> --revision main --default`. Preserve an existing trunk default. Stop on ambiguous resolution, conflicting defaults or errors; never take a default from another context implicitly.

Run `vibe --json wt switch --create campaign/<slug> --base main` (substitute the actual trunk) for a CoW/CAS-hydrated sibling worktree. Set `$WT_PATH` from the JSON `target_path` field. Immediately switch the agent session's active working target there: `cd "$WT_PATH"` in a persistent shell; in stateless shells use `cd "$WT_PATH" && ...` or `--path "$WT_PATH"` for every command and absolute `$WT_PATH/...` paths for file tools. Verify the root and branch, then run `vibe --offline install` inside `$WT_PATH` to hydrate `.vibe/specmap-authority.json`. Only if a non-YOLO sandbox returns `PermissionDenied` outside the root checkout, verify a clean trunk tree and use `git switch -c campaign/<slug>` in place; set `$WT_PATH` to that root. Stop on other failures.

Create a separate UUID context directory for this branch. Run `python3 -B ../steward-common/scripts/bind_context.py --context <steward-home>/contexts/<campaign-uuid> --repo "$WT_PATH" --revision campaign/<slug>` **without** `--default`. Resolve again and verify the returned ID. Write `settings.toml` with `goal_node = "<CAMPAIGN-ID>"`. Follow the [plan.toml schema](references/plan-schema.md) to record the `campaign` root, mandate and child `atom` slices. Never reuse the trunk or another campaign's plan.

**Refresh** after every open-campaign plan edit: from `$WT_PATH` run `python3 -B ../steward-goal/scripts/render_goal.py --resolve` and `python3 -B ../steward-tree/scripts/render_tree.py --resolve`; check both succeeded for this context.

**switch / pause.** Leave the current worktree and its plan intact. Select the destination campaign's existing worktree, retarget the session as above, verify its branch and resolved context, then run `steward-status`. To start a second campaign, use *new* from clean trunk with a different branch, worktree and UUID.

**add.** Append a new `[[mandate]]` and its `[[node]]` (`kind = "atom"`) under the active campaign in the resolved `plan.toml`; refresh goal and tree. Keep Mode 3 worker sub-cards change-local; never convert the slice atom to a group.

**record-fold.** Verify the dialect finalizer in `$WT_PATH`: VibeSDD requires `vibe change fold` then `vibe change close`; OpenSpec requires only `vibe change fold`; Spec Kit requires independently verified `tasks.md` in place. After `git commit` there, verify the SHA covers that slice. Set `evidence = ["<commit-sha>"]` and `state = "accepted"` on that slice's existing atom, then refresh. No finalizer evidence or commit means no acceptance.

**close.** In `$WT_PATH`, verify zero open unarchived changes, all required children accepted with commit evidence, and project gates green. Otherwise report the blockers. Mark the campaign node `accepted`, then run only `python3 -B ../steward-tree/scripts/render_tree.py --resolve`; the goal renderer requires an open campaign. Merge `campaign/<slug>` into trunk only on explicit owner instruction.
