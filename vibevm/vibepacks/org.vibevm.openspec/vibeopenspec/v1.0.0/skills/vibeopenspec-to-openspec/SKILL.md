---
name: vibeopenspec-to-openspec
description: "[Transition] Preview and explicitly detach receipted tooling from an OpenSpec project."
---

Run only on the operator's explicit request. This is a tooling removal, not an export or a reversal of graduation. Leave `openspec/**`, active pins, archives and accepted native norms alone.

1. Identify the target, its `openspec` directory, the absolute Vibe executable used for attach, the offline catalogue, and `.vibe/openspec-attach.json`. Resolve `flow:org.vibevm.openspec/vibeopenspec@1.0.0` to its exact installed slot `vibevm/vibedeps/org.vibevm.openspec.vibeopenspec/1.0.0`. Locate `skills/openspec-to-vibeopenspec/scripts/transition.py` **under that slot**, never relative to this loader card. Check the slot manifest's group, name, kind and version and the helper bytes against the independent pinned catalogue. Before removing anything, print the loader-free recovery command using the same helper path under the independent `org.vibevm.openspec/vibeopenspec/v1.0.0` catalogue slot outside the target. If the installed provider is gone, use that matching independent provider and the valid attach receipt. Refuse when neither source can be verified; do not download a replacement or infer ownership from a directory name.
2. Confirm active changes can resume with self-contained `tasks.md`. For graph-derived tasks the coordinator must already have the exact project/worktree/change/context binding. Compare the ordered entries, dispositions and checks using the Neon artifact map; include `--graph-tasks CHANGE SHA256` for each such change, using the expected portable bytes from the bound graph, **not** a digest taken from the file being checked. If graph authority is uncertain, evidence is unavailable, or portable bytes are stale, stop. Obtain separate authority to reconcile before restarting detach; do not rewrite tasks here.
3. Run a read-only preview (include the same graph arguments throughout):

   ```sh
   python3 -B "$helper" detach --target "$project" --source "$project/openspec" --vibe-bin "$executable" --registry "$catalogue"
   ```

   Review the exact `remove`, `restore`, `already removed` and `retain` paths, reasons and digest. Check remaining users of the package, mirror and projections with the operator; stop if any removal is still in use. No receipt is not evidence that an untracked file is removable.
4. Keep the target quiescent. Only after approval repeat the invocation with `--apply REVIEWED_DIGEST`. Other projections precede this card. If interrupted, invoke the independent helper with the identical arguments: preview the pending removal, then resume with the original approval. Never repeat an unfiltered uninstall, delete a nonempty directory recursively, or edit the receipt to silence drift. Report `incomplete` with its exact retained paths; ask for separate review of any unresolved ownership. A detached project needs no loader to keep working on its existing OpenSpec changes.
