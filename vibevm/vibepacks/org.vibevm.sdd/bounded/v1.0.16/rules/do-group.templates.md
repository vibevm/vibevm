# Group delivery records

Copy only the record needed by the current checkpoint in [Multi-party group delivery](do-group.md). Replace placeholders before use. Digests are lowercase SHA-256 over exact file bytes; never hash a rendered preview. The hub owns shared state; peers attest to a revision, not to mutable filenames.

## GROUP-STATE.toml

Use campaign-relative paths where possible and portable workspace bindings for repos. Keep personal settings and secrets out. `routing` is an open string, not an enum; omit it only for owner-confirmed discovery. `[routing_config]` is optional and driver-specific.

```toml
schema = 1
group_id = "catalog-wave-1"
wave = "managed-quotas"
routing = "<driver-id>"
topology = "pair"           # pair | star | custom
topology_rev = 1
stall_minutes = 30
status = "mode1-audit"
contract_rev = 0
contract_file = "CONTRACT.md"
contract_sha256 = ""
stand_manifest_path = ""
last_checkpoint = "SYNC-GATE-APPROVED"
resource_lock = [
  { name = "FORK_LOCK", resource = "wave-worktrees", holder = "catalog-lead", release = "closure" },
  { name = "BUILD_LOCK", resource = "build-slot", holder = "client-lead", release = "closure" },
  { name = "STAND_LOCK", resource = "loopback-stand", holder = "catalog-lead", release = "verified teardown" },
  { name = "CACHE_LOCK", resource = "wave-cache", holder = "client-lead", release = "closure" },
]

[routing_config]
# Non-secret driver settings only.

[[member]]
name = "catalog-lead"
roles = ["hub", "producer"]
handle = "<pinned-hub>"
dialect = "vibesdd"
agent = "<harness, model and effort as the owner chose; optional>"
repos = [{ path = "<workspace>/catalog-service", branch = "campaign/managed-quotas", base_sha = "<base>", head_sha = "<head>" }]

[[member]]
name = "client-lead"
roles = ["consumer"]
handle = "<pinned-consumer>"
dialect = "vibespeckit"
repos = [{ path = "<workspace>/catalog-client", branch = "campaign/managed-quotas", base_sha = "<base>", head_sha = "<head>" }]

[[edge]]
id = "catalog-read"
type = "api"
from = "catalog-lead"
to = "client-lead"
producer_repo = "catalog-service"
consumer_repo = "catalog-client"
artifact = "catalog-schema"

[[link]]
from = "catalog-lead"
to = "client-lead"
kinds = ["packet", "check", "gate"]

[[link]]
from = "client-lead"
to = "catalog-lead"
kinds = ["packet", "check", "report"]
```

Append members, edges and links for larger groups. `[[edge]]` records a contract boundary; `[[link]]` records who may send what to whom ([do-group-topology.md](do-group-topology.md)). On retopology, increment `topology_rev` and rewrite the links. Record a repo-level dialect where it differs from its lead's default. At freeze, persist one vote per pinned member (sender, revision, contract and inventory digests); at release persist repo pins, then checkpoint evidence per edge and repo snapshots. Update `status` and `last_checkpoint` only when their evidence is durable.

## SYNC-CONTRACT.toml

Immediately after Owner Gate 1, the hub writes `SYNC-CONTRACT.toml` once with `status = "owner-frozen"`; every `T0-FROZEN` vote attests to that final file digest, while `GROUP-STATE.toml` records `t0-draft` → `t0-frozen`.

```toml
schema = 1
contract_rev = 1
status = "owner-frozen"
contract_file = "CONTRACT.md"
contract_sha256 = "<digest>"

[[artifact]]
id = "catalog-schema"
owner_repo = "catalog-service"
path = "api/catalog.schema.json"
sha256 = "<digest>"

[[decision]]
id = "D1"
summary = "Read quotas from the catalog endpoint; writes are out of scope."
owner_approved_at = "<timestamp>"
applies_to = ["catalog-service", "catalog-client"]
```

Include prerequisite handoff artifacts and decisions in this inventory. Owner approval of choices does not itself meet the freeze quorum.

## stand-manifest.json

The consumer specifies the manifest and trigger interface at `T1b`; the producer materializes the files in the private stand directory. All file arguments are inside `<stand-dir>/`. Invoke the reviewed executable with argument arrays; no shell command strings. `reset` must be safe to repeat and leave the same seeded state.

```json
{
  "ca_cert": "<stand-dir>/tls-ca.crt",
  "topology": { "isolated_databases": true, "isolated_object_storage": true, "isolated_cursors": true, "separate_admin_user": true },
  "auth": { "subject_user": "devuser", "subject_secret_file": "<stand-dir>/devuser.pass", "admin_user": "standadmin", "admin_secret_file": "<stand-dir>/standadmin.pass" },
  "instance_a": "https://localhost:40443",
  "instance_b": "https://localhost:40444",
  "triggers_script": "<stand-dir>/trigger.mjs",
  "triggers": { "reset": ["reset"] },
  "teardown": "<stand-dir>/down.sh"
}
```

## STATUS-BOARD.md

The hub keeps it in the campaign directory and updates it at every delivery ([do-group-flow.md](do-group-flow.md)).

```markdown
# Status board: <wave> / topology_rev <rev> / <timestamp>

| Member | State | Last commit or delivery | At | Waits on |
| --- | --- | --- | --- | --- |
| <member> | working / checking / waiting / idle / unknown | <sha or message id> | <time> | <member, owner or nothing> |

Open stalls: <none, or member, minutes and the named dependency>
```

## Packet README.md

```markdown
# Packet <name>

- Base: <revision>; also applies at: <current head>
- Classification: status only / normative text / new or retired units / code
- Changes: <files, lines added and removed>
- Counts: <per status, before and after; lowered: N with reasons>
- Checks: <maker, checker, verdicts and report digests>
- Rulings announced: <ids or none>
- Open items: <list or none>
```

`SHA256SUMS` covers every other file in the directory.

## Check verdict

```markdown
# Check <round> at <commit>

Verdict: ready | send-back
Report: <path> (sha256 <digest>)
1. <send-back item: what, where, why>
```

## RULINGS.md

```markdown
| Id | Date | Ruling | Effect |
| --- | --- | --- | --- |
| Q1 | <date> | <one paragraph> | <what changes from now on, and what is re-applied next round> |
```

## JOINT-WITNESS.md

```markdown
# Joint witness: <wave> / contract_rev <rev>

| Repo | Branch | Commit SHA | Changes in Wave |
| --- | --- | --- | --- |
| <producer repo> | <branch> | <sha> | <delivered behavior> |
| <consumer repo> | <branch> | <sha> | <delivered behavior or 0 changes> |

- T0-FROZEN: <approved scope, contract and artifact digests, every member's vote>
- Per repo: <dialect, authentic pin, package identity>
- Per edge: <T1a/T1a+ fixtures and observed results; T1b vectors or reason inapplicable, manifest digest and trigger handoff>
- T2: <alerts and resolution or no wire change>
- SYNC-MOCK-READY / T3-STAND-READY: <packaged self-test, guard evidence, isolation/reset evidence>
- T3-HERMETIC: <entrypoint, expected and actual non-empty counters, zero off-loopback egress>
- T3-LIVE-UPSTREAM: <separate approval and result, or not run>
- Mock-Parity Ratchet: <captured fixtures and reruns, or no discrepancy>
- SYNC-JOINT-E2E-PASS: <joint results per edge>; down.sh: <zero containers, volumes and networks>
- Deferred External Prerequisites: <None or named dependency and owner>; accepted handoffs: <SHA, snippet, ordering and offline impact>
- Unified Owner Closure Gate: <decision, timestamp>; finalizers: <repo, operation and result>
```

## Canonical subject tokens

Use the exact subject token; carry group, edge, checkpoint, revision, sender, repo snapshot and evidence reference in the payload. Deduplicate deliveries by message ID.

| Purpose | Tokens in sequence |
| --- | --- |
| Confirmed roster and approved scope | `GROUP-JOIN`, `SYNC-PREP`, `SYNC-GATE-APPROVED` |
| Agree on exact contract; release pinned work | `T0-DRAFT`, `T0-FROZEN`, `SYNC-WAVE-START` |
| Verify fixtures and hand off stand | `T1a`, `T1a+`, `T1b` |
| Stop before a wire change at `T2` | `Wire-Change-Alert` |
| Topology change | `TOPOLOGY-REV` |
| Packet life | `PACKET-READY`, `PACKET-ACCEPTED` or `PACKET-RETURNED`, `PACKET-LANDED` |
| Independent check | `CHECK-REQUEST`, `CHECK-VERDICT` |
| Liveness | `STALL` |
| Joint readiness (either order) | `SYNC-MOCK-READY`, `T3-STAND-READY` |
| Record joint checks and authorize teardown | `T3-HERMETIC`, optional `T3-LIVE-UPSTREAM`, `SYNC-JOINT-E2E-PASS` |
