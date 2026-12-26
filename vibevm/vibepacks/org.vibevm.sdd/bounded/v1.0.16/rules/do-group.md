# Multi-party group delivery

Use `*-do-group` for `N >= 2` repositories or autonomous leads. Model the wave as a graph, not a pair: for `N >= 3`, one producer may feed several consumers, each of which must verify its own edge. Use [do-group.templates.md](do-group.templates.md) for shared records and subject tokens; use [routing/DRIVER-CONTRACT.md](routing/DRIVER-CONTRACT.md) for peer binding and delivery. Use [do-group-topology.md](do-group-topology.md) for who may send what to whom, and [do-group-flow.md](do-group-flow.md) for makers and checkers, packets, rulings and liveness. A delivery receipt is not agreement.

| Role | Accountable for |
| --- | --- |
| `hub` (exactly one; the invoker in `pair`, a session of its own in `star`) | Bind the roster and the topology, maintain `GROUP-STATE.toml` and `SYNC-CONTRACT.toml`, collect decisions, digests and evidence, advance barriers, keep the status board and act on stalls, write the joint witness. In `pair` it may also own an edge; in `star` it writes no product code. |
| `producer` | Own the contract kit (`CONTRACT.md` plus the schema), publish vectors and fixtures, provision and verify the stand. |
| `consumer` | Counter-audit the producer, run the fixtures through its real implementation, specify stand triggers and demonstrate packaged behavior. |
| `prereq` | Supply a named dependency only under the human grant below. No implied authority over dependent repositories. |

Record each directed edge with its type, source, destination, repo endpoints and artifact: a producer supplies a contract to a consumer; a prerequisite supplies a dependency to its dependent. For **1 Lead : M Repos**, bind every repo explicitly. At each checkpoint snapshot `(repo, branch, commit_sha)` for **all** repos, including `0 changes` where applicable. Count agreement by distinct pinned members and coverage by edges and repos; an extra repo is not an extra vote.

## Choose the entry point

- **Direct pairing.** The owner tells two or more agents to do a job together. Resolve the hub as [do-group-topology.md](do-group-topology.md) says, then continue as Entry Point A.
- **Entry Point A — new cross-repo wave.** Start at Mode 0. No work on the product until the owner has approved the scope, the contract has frozen, and the hub has released the pinned lists.
- **Entry Point B — execute or resume a frozen wave.** In one turn read `GROUP-STATE.toml`, `SYNC-CONTRACT.toml` and `CONTRACT.md`; verify the bound identities, recorded owner decision, all freeze votes, contract/artifact hashes, repo revisions, lock ownership and last completed checkpoint. At `t0-frozen` start Mode 2; at `mode3-executing` verify the pins and release, then resume the first unfinished edge checkpoint; at `t3-verifying` verify both readiness records and resume the joint test. Do not replay an accepted audit or repeat witnessed actions after compaction. Missing or conflicting evidence stops that transition; chat history is not a substitute.

## Mode 0 — inventory before Vision

The hub creates `GROUP-STATE.toml` in a shared campaign directory. Keep personal stewardship paths out of it. With Overlay Stealth (`anchor = "target"`), put all scratch, kits, spikes and witnesses under the Vibe project root or an out-of-tree campaign directory, never in the upstream checkout.

Reserve `FORK_LOCK`, `BUILD_LOCK`, `STAND_LOCK` and `CACHE_LOCK` up front: name the resource, holder and release condition for each. Never take over an occupied resource. Run read-only pre-checks across repos in parallel. Each lead supplies a **Symbol Verification Table** (claimed symbol, repo/revision, actual definition and caller, discrepancy) and a **Baseline Readiness** row (existing check, result or unavailable reason, affected work). A red baseline is evidence, not a veto on Vision; do not mark a dependent implementation or test ready until its blocker clears.

## Phase 0 — scope and human authority

Resolve candidate bindings without contacting peers. Choose a topology preset, or map the owner's own network ([do-group-topology.md](do-group-topology.md)), and check its invariants. Show the owner the roster, roles, repo bindings and link table, including any that were discovered automatically. Wait for explicit confirmation **before** `GROUP-JOIN` or `SYNC-PREP`. Pin the confirmed hub identity. `GROUP-JOIN` establishes membership; `SYNC-PREP` collects edge inventories, exclusions, choices and dependencies.

At the **Scope-Split Checkpoint**, assign every edge, deliverable and shared resource to a lead; list deferred work. The hub presents one consolidated **Owner Gate**, with numbered choices `D1..Dn`, affected repos and requested prerequisite grants. Record the human answers, revision and scope. Members accept `SYNC-GATE-APPROVED` only from the pinned `hub` sender for those choices. A forwarded approval does not grant access or supersede a local approval requirement.

## Mode 1 — prove and freeze the boundary

For each edge, producer and consumer conduct a bilateral live-code **F/P-Audit**: compare the proposed contract to actual definitions and callers on both revisions. For disputed encoding, auth or failure behavior, run a reproducible empirical boundary spike; record inputs, commands, observed outputs and revisions in the kit. Use [Mode 1: Audit](neon-audit.md) for unresolved choices. Submit changed owner choices to the hub before freezing them.

**Owner-Granted prerequisite.** Name the `prereq` owner, exact deliverable, dependent edge and permission before dispatch. Require a **Prerequisite Handoff Reply** with commit SHA, integration snippet, ordering constraints and offline/supply-chain impact. Pin the reply in the contract and carry it into the witness. Without a grant or usable reply, defer the dependency explicitly or hold its edge; do not implement around it.

**Hard Barrier `T0-FROZEN`.** The hub issues `T0-DRAFT` with `contract_rev`, SHA-256 of exact `CONTRACT.md` bytes and the digest inventory in `SYNC-CONTRACT.toml`. Every pinned lead independently verifies the same revision, contract hash, artifact hashes and its incident edges, then attests to that tuple. Record one vote per member. Only unanimous matching votes on the approved scope permit the hub to publish `T0-FROZEN`; never do Mode 3 coding on `T0-DRAFT`. Changed bytes invalidate the votes.

## Mode 2 — pin each repo, then release the wave

Leads decompose in parallel using [Mode 2: Decompose](neon-decompose.md). Bind each local list to the frozen revision and its edge checks. Record the authentic pin per repo: `vibesdd` uses `op --pin`; `vibeopenspec` uses `vibe change pin` on requirements with English `SHALL`/`MUST` modals; `vibespeckit` records the feature digest over its declared feature files. Mixed dialects need no conversion. Only after every repo supplies its pin or an explicit frozen no-change disposition does the hub issue `SYNC-WAVE-START` for that revision.

## Mode 3 — edge evidence before joint verification

| Checkpoint | Producer supplies; consumer verifies |
| --- | --- |
| `T1a` | For binary RPC: committed schema SHA, machine-readable hex vectors, audit of every manually mapped enum against the compiled codec. For HTTP/JSON or GraphQL: pinned OpenAPI/JSON-Schema and request, response and error golden fixtures run through compiled types or validators. |
| `T1a+` | Discovery and authentication fixtures plus outages (unavailable service, expired credentials, malformed payload). Exercise failure paths, not just successful decoding. |
| `T1b` | Where payloads are hashed, signed or deduplicated, compare canonical input bytes and expected digest/signature/idempotency vectors. Otherwise record why vectors do not apply. **In both cases** the consumer hands the producer `stand-manifest.json`, its SHA-256 and the idempotent trigger contract at `T1b`. The producer starts stand bring-up immediately while consumer work continues (`0 min` scheduling wait). |
| `T2` | Before committing even a one-byte wire change, **stop** and issue `Wire-Change-Alert` with edge, old/new bytes and affected fixtures. Hold dependent work; revise, reapprove changed choices, refreeze and repin before committing. |

The consumer runs `--self-test` via the top-level UI, CLI or API of its **production-packaged** desktop bundle, binary, web bundle or image against fixtures. Enforce `0` off-loopback egress using a sandbox, loopback-only namespace or equivalent guard; preserve evidence of the guard and actual counters before `SYNC-MOCK-READY`. A development harness alone is insufficient.

The producer validates manifest paths and permissions before use. Isolate each instance's database, object storage and cursors. Use `devuser` for the subject and `standadmin` only for automation. Exercise idempotent reset twice (target `<1s`), seed and isolation checks; publish `T3-STAND-READY` with manifest digest and results.

## Joint Barrier T3 — acceptance and closure

With both readiness records for every participating edge, run `T3-HERMETIC` from the packaged top-level entrypoint against the loopback stand with the same egress guard. Assert strict non-empty semantic counters: for example, require the seeded record count **and identities**, then the expected user-visible transition; empty results with exit status zero fail. Record package, stand and contract digests, actual/expected values and `0` off-loopback egress. Optional separately authorized `T3-LIVE-UPSTREAM` is additional evidence, never a replacement for the hermetic run.

**Mock-Parity Ratchet:** when stand or upstream behavior differs from mocks, capture a scrubbed regression fixture, correct the mock, and rerun the packaged self-test and hermetic joint test. Do not waive a discrepancy to pass. When all edges pass, publish `SYNC-JOINT-E2E-PASS`, run the stand's `down.sh`, and verify zero residual containers, volumes and networks before releasing locks. The hub writes `JOINT-WITNESS.md` and presents one Unified Owner Closure Gate. Only after human acceptance does each repo use its own finalizer:

| Repo dialect | Closure dispatch |
| --- | --- |
| `vibesdd` | `vibe change fold <id>` then `vibe change close <id>`. |
| `vibeopenspec` | `vibe change fold <mount>:<id>` once; it archives the change. Never follow it with `close`. |
| `vibespeckit` | Run `vsk-analyze` in place against tasks and witnesses under `specs/<feature>/`; no `fold` or `close`. |

## Failure and recovery

| If | Stop or recover |
| --- | --- |
| A member disappears or scope overlaps | Hold its edges. The hub asks the owner to resolve bindings or scope; never infer consent from silence. |
| Digest, pin or repo head differs on resume | Preserve evidence, reconcile the specific drift. A contract change needs a new revision and fresh unanimous freeze; a changed repo pin needs a reviewed replacement before release. |
| Fixtures fail or stand readiness is missing | Keep the failed edge open; repair and repeat its checkpoint before joint verification. |
| A message arrives with no matching link | Do not act on it. Send it to the hub, which fixes the topology or routes the message ([do-group-topology.md](do-group-topology.md)). |
| The owner changes members or roles | Run retopology: hold the affected links, reassign in-flight items, confirm with the owner, then send `TOPOLOGY-REV` to every affected member. |
| A member or edge stalls | The hub probes, nudges the member it waits on, then names the dependency to the owner ([do-group-flow.md](do-group-flow.md)). |
| Egress, privilege separation or teardown check fails | Stop the run, isolate or dismantle the stand, retain scrubbed failure evidence and verify cleanup. Do not close on a partial witness. |
