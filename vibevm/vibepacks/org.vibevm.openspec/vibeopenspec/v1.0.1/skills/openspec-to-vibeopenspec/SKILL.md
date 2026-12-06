---
name: openspec-to-vibeopenspec
description: "[Transition] Preview and explicitly attach enhanced tooling to an existing OpenSpec project."
---

Use this card only when the operator asks to attach. Installing a package, loading a boot lane, or opening a change is not consent. The authored `openspec` directory stays in place. Do not initialize a project, choose a task graph, write change metadata, or run a change command.

1. Identify the target project and its existing `openspec` source directory. Obtain the pinned `flow:org.vibevm.openspec/vibeopenspec@1.0.1` provider independently of the target. Locate [the helper](scripts/transition.py) in that provider. Supply an absolute local Vibe executable and an explicit offline catalogue containing the matching slot. There is no download or executable lookup. Use a private scratch directory outside the target; Python 3.11 or newer is required.
2. Run the preview below. The helper uses a disposable Vibe consumer and isolated user settings there; it writes nothing to the target during preview. A review names the project, source, full dialect row, provider and slot, portable binding, derived mount, receipt, and individual path states. No skill is projected by default. To request a declared skill, append `--skill NAME` before review (repeatable); this selects the project-scoped Codex loader only. Never invoke an unfiltered skill install.

   ```sh
   python3 -B "$helper" attach --target "$project" --source "$project/openspec" --vibe-bin "$executable" --registry "$catalogue"
   ```

3. Review the paths and hashes with the operator, including any new project identity. Resolve conflicting rows, occupied names, ambiguous identities, or linked paths before proceeding. The binding names the portable task file and declares no local runner. Attaching is not a successful implementation check.
4. Only after approval repeat the identical invocation with `--apply REVIEWED_DIGEST`. Keep the target quiescent during publication. The target-local `.vibe/openspec-attach.json` records intent, original bytes for extensions, and completed paths. On interruption, repeat with the same digest and inspect the receipt against the actual files. Do not delete the receipt, overwrite drift, or substitute another catalogue to force completion. An identical completed attach has nothing further to publish.
