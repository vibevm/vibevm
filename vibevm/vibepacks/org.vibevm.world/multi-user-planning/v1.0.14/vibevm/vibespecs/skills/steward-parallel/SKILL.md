---
name: steward-parallel
description: Inspect an existing campaign for parallel-ready tasks, path and resource conflicts, and review backlog. Use when choosing a parallel work window or diagnosing contention; produces advisory JSON without dispatching jobs or changing the plan.
---

<status stage="impl" state="done"/>

# Steward parallel {#root}

@fact:PARALLEL-SKILL-SCOPE Analyze the current plan without changing its format,
ids, dependencies or acceptance. The helper is read-only and grants no execution
authority. A coordinator resolves the exact current context and owner scope by
the ordinary stewardship rules; reuse a verified warm context. A worker uses
only its packet's named inputs and never discovers or claims personal central
state. @status:impl/done

@fact:PARALLEL-SKILL-LAW Read
[parallel-execution.xml](../../flows/multi-user-planning/parallel-execution.xml)
when selecting or reviewing a parallel window. The coordinator still owns
dispatch judgment and acceptance. Parallelize ready independent tasks or bounded
disjoint subwork inside one ready task; do not remove prerequisites. Review and
preparation can overlap production on separately identified stable subjects.
@status:impl/done

@fact:PARALLEL-SKILL-RUN Pass the plan and its repository root explicitly, or, as
the coordinator, run the installed helper from anywhere in the bound checkout.
For the second form, use the path to the installed script and omit `--home`
to use the configured steward home. Both forms accept repeated `--task-file`
and optional `--bindings`. A missing or ambiguous binding produces a refusal.
The `advisories` array reports an accepted cursor alongside active leaves; it
does not select a replacement or change the plan. Python 3.11+ is required.
@status:impl/done

```text
python -B scripts/parallel_frontier.py --plan <plan.toml> --repo <repository-root> --task-file <task-group.json>
python -B <installed-scripts>/parallel_frontier.py --resolve --home <steward-home>
```

A plan node can declare its outer perimeter inline. Include both arrays, even
when one is empty. For example, a read-only node can contain:

```toml
read_paths = ["docs/guide.md"]
write_paths = []
```

A task-file row with the same node id can supply the perimeter instead. If both
sources declare it, their repository-normalized read sets and write sets must
match. An invalid or unequal pair anywhere in the plan refuses the report with
`SCOPE_CONFLICT` (exit 2, no batches). Duplicate task-file ids are `TASKS_INVALID`.
A lone incomplete or invalid declaration is unknown and cannot enter a batch.

@fact:PARALLEL-SKILL-BINDINGS Optional `--bindings <bindings.json>` supplies
schema 1, `plan_id`, `plan_revision`, `plan_sha256` of the raw plan TOML and
`tasks` entries with `id`, `read_paths`, `write_paths`, and `resources` entries
with `id` and `mode` (`exclusive` or `shared`). Narrow the task's existing outer
paths; never use bindings to expand authorization. This local disposable input
is neither a second plan nor a repository index, job queue, live reservation or
proof of source freshness. The helper accepts repository-contained paths;
external documentation requires separately bound coordination. Read `--help`
for the current command interface. @status:impl/done

### Prepare one private packet (coordinator only)

```text
python -B <installed-scripts>/export_worker_context.py --resolve [--home PATH] --plan-id ID --plan-revision N --plan-sha256 HEX --node ID --base OID --candidate OID --out FILE [--task-file PATH]... [--bindings PATH]
```

Run from the bound checkout. Pin the digest of the original plan bytes, not a
rendering, and supply full IDs of two local commits. Task files and narrowing
bindings follow the frontier rules above. Only the leaf's ID, title, effective
read and write paths, acceptance and pinned revisions go into the JSON. The
coordinator must have the owner review free-text acceptance for private content
before release. A sensitive locator causes refusal rather than a rewritten check.

Use a new filename in a caller-owned 0700 directory outside the checkout and
steward home, with no symlink in the destination path. The POSIX exporter
checks the binding and plan again before publishing the complete 0600 file.
A refusal exits 2 without a packet; on other platforms it reports
`UNSUPPORTED_PLATFORM`. Deliver only the file, never the invocation or private
source locations. Export changes no central state and authorizes neither
execution nor acceptance.

@fact:PARALLEL-SKILL-INTERPRET Inspect `ready`, `active`, `review_queue`,
`completion_gated`, `blocked`, `conflicts` and `proposed_batches` in the JSON.
`completion_gated` is acceptance information only: a node's own
`completes_after` withholds its acceptance and never its start, its dispatch or
anything about its descendants, so a gated parent's children stay ready.
For each ready or active node, `scope_source` identifies its declaration (`inline`,
`task-file`, `both` or `none`); `perimeter_origin` describes its effective paths
(`declared`, `bound` or `unknown`). Narrowing paths changes the origin to `bound`
without changing the source. Only a verified binding supplies resource demands;
a shared demand does not establish available capacity. `policy_state` is `requires-binding` and
`dispatch_authorized` is always `false`, even when explicit perimeters are
compatible. Before an authorized dispatch, verify actual source snapshots,
live writers/jobs, semantic independence, current resource capacity and one
integration owner. The helper does not acquire locks or measure resources.
Resolve gaps under existing authority without asking again merely because the
tool is advisory. @status:impl/done

@fact:PARALLEL-SKILL-NEXT Return the useful candidate window, conflicts and
missing facts, including any need to judge existing candidates before adding
producers. A planning/status request ends with that analysis. During authorized
execution the coordinator can issue exact packets after resolving those facts;
this helper itself starts nothing. Select economical checks under
[verification-selection.xml](../../flows/multi-user-planning/verification-selection.xml).
After interruption, reconcile surviving jobs and retry episodes under
[interruption-recovery.xml](../../flows/multi-user-planning/interruption-recovery.xml)
before replacing a worker. @status:impl/done
