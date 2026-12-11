---
name: vibe-workflow-driver
description: Answer from local change evidence or dispatch an explicitly requested workflow track.
---

Work in the consumer root. Match the request to one row, then follow that destination. A status question, tutorial or unknown request does not authorize a workflow, a migration or a search of private plans. An exact change ID is not a workflow session ID.

| Request | Destination | Permitted first action |
|---|---|---|
| Status without an ID | `vibe` | `vibe change list` |
| Unknown usage | `vibe` | `vibe workflow diagnose` |
| Status for an exact change ID | `vibe-inspect` | `vibe change show ID` |
| Status for an explicitly matched Track L campaign | `vibe-adopt` | Read the matched plan |
| Start an agreed local change | `vibe-change` | `vibe change new --title TITLE` |
| Update a retained change | `vibe-change` | `vibe change show ID` |
| Build a selected change | `vibe-build` | `vibe change check ID` |
| Review a selected change | `vibe-fold` | `vibe change review ID --against REF` |
| Compare open changes | `vibe-fold` | `vibe change list` |
| Onboard with one agreed change | `vibe-change` | `vibe change show ID` |
| Deliver one bounded change | `vibe-do` | `vibe change list` |
| Deliver a high-uncertainty or multi-domain program | `vibe-do-big` | `vibe change list` |
| Coordinate cross-repository delivery | `vibe-do-group` | Identify participating repositories |
| Preview an import | [Import](references/import.md) | `vibe workflow diagnose` |
| Preview adoption | [Adopt](references/adopt.md) | `vibe workflow diagnose` |
| Start the bridge track | [Bridge](references/bridge.md) | Run the checked launcher |
| Start the upgrade track | [Upgrade](references/upgrade.md) | Run the checked launcher |
| Start the deslop track | [Deslop](references/deslop.md) | Run the checked launcher |
| Resume a named workflow session | `vibe-workflow-driver` | `vibe workflow status --session SESSION` |

**Ordinary answer.** Give the object (ID and title, or project), its revision, completion supported by observed evidence, the blocker or unfinished item, and the next action with its write effect. Say “unknown” for missing evidence. With no change, explain the smallest eligible start: agree one intent and acceptance example before creating a local change. With several candidates list their titles/slugs and ask which; never pick the newest. For an exact ID read that change, not a similarly titled neighbor. A request to review or update begins with a preview, not acceptance of a diff.

**Track L exception.** Only for an explicit campaign request, with `org.vibevm.sdd/quickplan` installed and an exact binding to this project, worktree, revision and goal, read the caller-identified plan and follow its outward change IDs. Otherwise use ordinary status; never enumerate private contexts to guess a match. Keep private paths out of shared records.

**Compare.** For each ID read `vibe change review ID --against REF --with-coverage` against the same target. Name the source revision, target ref and resolved revision, affected addresses (including ancestor/descendant overlap), evidence gaps and per-ID readiness. Do not rank by age or treat individually fresh pins as batch approval. After a separately authorized fold, resolve the new target and preview every remaining ID again; a formerly applicable replacement may now be stale.

**Onboard.** Follow one real, agreed ID. Read its declared intent and acceptance; identify the promised behavior and its named witness. Run only that witness if authorized, and report its observed count and result. Show `vibe change fold ID --plan-only` beside the acceptance. End with the next read-only action, `vibe change review ID --against REF`. Do not apply or close as part of the walkthrough.

**Explicit tracks only.** For bridge, upgrade or deslop use one stable, nonempty creation key for this request. From the consumer root (substitute the requested track and key):

```sh
bash vibevm/vibedeps/org.vibevm.sdd.vibesdd/1.0.16/bootstrap/workflow-driver.sh bridge bridge-first
```

`VIBE_BIN` selects the engine. Without Bash, probe its `workflow {start,status,next,decide,diagnose} --help` verbs individually in order. At the first missing verb report `Unsupported workflow verb: VERB; use a capable binary.` After all probes succeed, run `vibe workflow diagnose`, then `vibe --json workflow start --track TRACK --creation-key KEY` once. The engine checks track capability before allocation. On `WF-UNSUPPORTED-TRACK`, return that diagnostic and the required `workflow start --track TRACK` capability. Stop on failure: no alternate engine, track, migration or manual session. Version numbers do not establish capability. Import and adopt previews never use this launcher or allocate a session.

Read the returned `session_id`. Resume with that ID: inspect status and fetch `vibe workflow next --session SESSION` without an ACK. Return its prompt, refusal or decision sheet as issued. Do not start again or loop.

**Evidence and consent.** Only for an ordinary evidence step, an authorized operator submits `vibe workflow next --session SESSION --ack STEP --issued-generation GEN --evidence FILE`. After a lost reply retry the same step, original issued generation and identical evidence bytes. On `awaiting-owner`, stop: evidence is not approval. Only the owner with independent proof for the issued effect may submit `vibe workflow decide --session SESSION --step STEP --issued-generation GEN --actor human --confirm-digest DIGEST --proof PROOF`. A different digest or generation requires fresh review; never synthesize proof.
