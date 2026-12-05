---
name: vibeopenspec-to-openspec
description: "[Transition] Preview and explicitly detach receipted tooling from an OpenSpec project."
---

Run only on the operator's explicit request. Plain detach removes tooling; `--pristine-export` makes a separate OpenSpec copy instead. Neither mode edits `openspec/**` or reverses graduation. Keep active pins, archived closures and accepted native norms live.

1. Identify the target, its `openspec` directory, the absolute Vibe executable used for attach, the offline catalogue, and `.vibe/openspec-attach.json`. Resolve `flow:org.vibevm.openspec/vibeopenspec@1.0.0` to its exact installed slot `vibevm/vibedeps/org.vibevm.openspec.vibeopenspec/1.0.0`. Locate `skills/openspec-to-vibeopenspec/scripts/transition.py` **under that slot**, never relative to this loader card. Check the slot manifest's group, name, kind and version and the helper bytes against the independent pinned catalogue. Before removing anything, print the loader-free recovery command using the same helper path under the independent `org.vibevm.openspec/vibeopenspec/v1.0.0` catalogue slot outside the target. If the installed provider is gone, use that matching independent provider and the valid attach receipt. Refuse when neither source can be verified; do not download a replacement or infer ownership from a directory name.
2. Confirm active changes can resume with self-contained `tasks.md`. For graph-derived tasks the coordinator must already have the exact project/worktree/change/context binding. Compare the ordered entries, dispositions and checks using the Neon artifact map; include `--graph-tasks CHANGE SHA256` for each such change, using the expected portable bytes from the bound graph, **not** a digest taken from the file being checked. If graph authority is uncertain, evidence is unavailable, or portable bytes are stale, stop. Obtain separate authority to reconcile before restarting detach; do not rewrite tasks here.
3. Choose one mode. For **pristine export**, use the bound helper, executable, catalogue and graph evidence from steps 1–2. Select a new output directory outside the project and catalogue, under an existing, operator-controlled parent. Keep the parent and live project quiescent throughout preview and copy. Do not select an alias, a symlink, or a path containing `..`.

   ```sh
   python3 -B "$helper" detach --target "$project" --source "$project/openspec" --vibe-bin "$executable" --registry "$catalogue" --pristine-export "$output"
   ```

   Review the `copy` and `omit` inventories relative to `openspec`: directory entries and SHA-256 file hashes. The output will contain the **contents** of `openspec` directly. Only recognized change pins and archived closure records are omitted; unknown sidecars, portable tasks and edited specs are copied as authored. Preview creates nothing. After approval, repeat the same command with `--apply REVIEWED_DIGEST`. If the source or output identity changed, preview again. Never merge into an existing directory, even after an interrupted export; inspect the partial copy and choose a fresh path. Stop here: export does not authorize tooling removal.

   For **compatible detach**, run this read-only preview instead (include the same graph arguments throughout):

   ```sh
   python3 -B "$helper" detach --target "$project" --source "$project/openspec" --vibe-bin "$executable" --registry "$catalogue"
   ```

   Review the exact `remove`, `restore`, `already removed` and `retain` paths, reasons and digest. Check remaining users of the package, mirror and projections with the operator; stop if any removal is still in use. No receipt is not evidence that an untracked file is removable.
4. Keep the target quiescent. Only after approval repeat the invocation with `--apply REVIEWED_DIGEST`. Other projections precede this card. If interrupted, invoke the independent helper with the identical arguments: preview the pending removal, then resume with the original approval. Never repeat an unfiltered uninstall, delete a nonempty directory recursively, or edit the receipt to silence drift. Report `incomplete` with its exact retained paths; ask for separate review of any unresolved ownership. A detached project needs no loader to keep working on its existing OpenSpec changes.
