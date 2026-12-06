---
name: vsk-analyze
description: Compare a feature's intended behavior with its authored artifacts, lowered units, verification links and observed cases, without changing the feature.
---

Work from the selected project node. Confirm the node coordinate, revision, declared source directory, Spec Kit edition, mount and exact feature directory. Resolve ambiguity with the caller; a checkout pointer or a similarly named directory is not sufficient. Record which of spec, plan and tasks exist. If the feature is missing, report `missing-feature` and stop. Read each intended requirement and behavior in the source: which plan decision implements it, which task exercises it, and which expected result would distinguish success from failure? Cite paths and passages for gaps or contradictions, including checked tasks with no case.

### Inventory and graph

Form `PREFIX` as `spec://<group>/<project>/<mount>/<feature>/` from those selected components. Keep the final slash. Substitute that value in each command and run from the selected node:

```sh
vibe units --space change --address-prefix "$PREFIX" --json
vibe select --where "scope:$PREFIX" --json
vibe select --where "lacks:verifies scope:$PREFIX" --json
```

Compare intended addresses with `units[].address` and source ranges, then with the graph's `results[].uri`. Record extra as well as missing units. For each query inspect `truncated` before interpreting omissions. A capped result is `truncated`: narrow or increase the limit and recheck, or leave the unanswered comparisons unknown. A failed query is unknown, not empty. Use this decision order for each intended requirement:

| Observation on complete reads | Finding |
| --- | --- |
| No typed units in the feature inventory | `zero-typed-units`; inspect edition, source ranges and lowering diagnostics. |
| Intended address absent from inventory | `missing-unit`; do not infer a trace verdict. |
| Unit present, address absent from the scoped graph | `missing-graph-node`; a negative lacks query cannot clear it. Do not refresh the mirror during analysis. |
| Present in both, address returned by the lacks query | `unverified`; no verifies link was found for this unit. |
| Present in both, address absent from complete lacks results | `linked`; identify the verifying case. This alone does not show that the case ran. |

### Verifier discovery

Read the following inventories; extension declarations describe capabilities, not commands to execute:

```sh
vibe list --kind stack --json
vibe list --kind lang --json
vibe extensions --json
```

Resolve the project's explicit schema-1 verification binding (`[[binding]]`, `provider = "<group>/<name>"`, `enabled`, `target_args`) for the gate. No matching binding: `not-configured`. Disabled: `skipped`. A required gate remains outstanding in either case. Refuse ambiguous, duplicate or malformed bindings. For an enabled row, find the unique full group/name and kind in `vibe.lock`; match its version and content hash to the language inventory, not merely its short name. Check the installed slot for that locked release, including manifest identity and release integrity. A stack listing or a hook with a familiar name cannot supply the binding.

Read `verify-capability.toml` from that slot. Require schema 1, exact provider and version, recognized marker syntax and the provider's approved verification argv. Require `verify.read_only = true`, `working_dir = "."` and `evidence_kind = "nonzero-test-run"`. Substitute validated local `target_args` only into their designated positions; keep arguments separate, never evaluate a shell string. Cross-check the bound local runner and target availability. A valid available route is `selected`, not already run. A required unavailable runner, target, or invalid descriptor is `blocked` even when every requirement has a graph node and link. Never run a fix or post-install hook as a verifier.

### Case record and decision

Use an authorized read-only run or inspect an existing same-revision run for the bound target. Report invocation, inputs, expected result, observed behavior, runner outcome and **actual tests executed**. A zero-test success is `unwitnessed`; absent run evidence means count unknown, not zero. Keep a failure and its observed mismatch visible. Compare the demonstrated behavior with the requirement, not just the runner exit code.

### Hygiene and boundary checks

Run `python3 -I -B <skill-dir>/scripts/hygiene_check.py` read-only when inspecting feature artifacts: pass `--task-refs` on `tasks.md` to surface phantom `[x]` completions whose referenced paths are missing, symlinked or outside the project, and `--closed-vocab KEY:V1,V2,...` to flag undeclared status/token values or canonical-constraint mismatches.

Run a cross-consumer ripple check **only** when the change crosses a public signature, default, schema, lock or permission boundary; skip it otherwise. Run the `reality` drift check (`--reality-drift` against `vibe.lock` and physical paths, ignoring `PROP-085` neighbour blocks) **only** on explicit owner request; skip unless requested.

Return the feature evidence contract (`<vibespeckit-slot>/references/feature-evidence-contract.md`) fields separately: artifact presence, intended and observed units, scoped trace links and gaps, verifier disposition, witnessed cases and independent owner acceptance (pending without a scoped decision). Do not change files or local state, repair mirrors, fold changes, or substitute baseline coverage for this analysis.
