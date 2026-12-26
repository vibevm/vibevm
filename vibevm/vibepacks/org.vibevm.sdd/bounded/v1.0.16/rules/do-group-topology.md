# Group topology

Read with [Multi-party group delivery](do-group.md). A topology says who may send what to whom. The hub binds it in Phase 0, together with the roster, and keeps it current. Records are in [do-group.templates.md](do-group.templates.md).

## The usual entry: direct pairing

Most groups start when the owner tells two or more agents to do a job together: "you and you, build this", in one message that names them all or in one message to each. The member that the owner names as hub is the hub. Otherwise the hub is the agent that received the request first and was asked to start, or the agent named first when one message went to all of them. If that is still ambiguous, ask the owner once. Never let two members act as hub. Before it contacts anyone, the hub picks a preset below, shows the owner the roster and the link table, and waits for confirmation.

## Links

A topology is a set of members and directed links. Each link carries one or more kinds:

| Kind | Meaning |
| --- | --- |
| `task` | The sender may assign work; the recipient executes it. |
| `packet` | The sender delivers an artifact for acceptance. |
| `check` | The sender asks for an independent check; the verdict comes back on the same link. |
| `report` | Status, evidence or a question goes back to whoever assigned the work. |
| `gate` | Relay of an owner decision. Only the hub sends it. |
| `land` | Standing permission to land a packet once its acceptor has accepted it, with no further relay. |

Each message travels along a recorded link of the matching kind. A message with no such link is a routing defect. Its recipient does not act on it, sends it to the hub (to the owner if the defect involves the hub), and the hub fixes the topology or routes the message.

## Invariants

The hub checks these when it binds a topology and after every change. A violation is shown to the owner with a proposed fix, never silently repaired.

1. Exactly one hub. Owner gates enter and leave the group only through the hub.
2. Each deliverable has exactly one `task` source. `task` links form no cycle.
3. No member assigns work to another member's executors. Work for an executor goes through the member that owns it.
4. Every packet has an acceptor and a lander. Name the lander's `land` link explicitly, or every landing needs a relay.
5. Every deliverable that gates the product has a checker that is not its maker ([do-group-flow.md](do-group-flow.md)).
6. Every member has a path to the hub. Every executor has a `report` link to whoever tasks it.
7. Peer messages never carry owner approval ([routing/DRIVER-CONTRACT.md](routing/DRIVER-CONTRACT.md), `authority_boundary`).

## Presets

**`pair`** is the default for two members and a short wave. The invoker is the hub and also leads its own repository; the other member leads the other repository. Each lead tasks only its own executors.

| From | To | Kinds |
| --- | --- | --- |
| hub-lead | peer lead | `packet`, `check`, `gate` |
| peer lead | hub-lead | `packet`, `check`, `report` |
| each lead | its executors | `task` |
| executors | their lead | `report` |

**`star`** is the default for three or more members, for a campaign longer than one session, and whenever the owner asks for a dedicated coordinator. The hub is a session of its own. It coordinates, keeps group state, makes and checks deliverables through its own workers, and writes no product code. Each repository has a lead. An implementer receives tasks only from its lead.

| From | To | Kinds |
| --- | --- | --- |
| owner | hub | decisions |
| hub | leads | `packet`, `gate`, check verdicts |
| leads | hub | acceptance, `report`, questions |
| lead | its implementers | `task`, `land` |
| implementers | their lead | `report` |
| hub | hub workers (makers, checkers) | `task` |
| hub workers | hub | `report` |

A product lead with a separate implementer, such as a designer and an architect over one repository, is a `star` in which that lead owns the implementer.

## A topology of the owner's own

The owner may describe any network: names, roles, who reports to whom, who may assign work. The hub maps each relation onto link kinds, then checks the invariants. It lists each violation and gap with a proposed fix. Examples: "packets from X have no checker", "implementer Y has two task sources", "no one lands packets for repository Z". The resulting link table is shown at the Phase 0 roster confirmation and pinned as `topology_rev = 1`. A preset may serve as the starting point and be edited from there.

## Retopology

Retopology starts when the owner adds, removes, renames or reassigns a member, changes a role, switches preset, or names a replacement for an unreachable member.

1. The hub stops new work over the affected links.
2. It inventories the in-flight items on those links (tasks, packets, checks) and who holds each.
3. It computes the new link table and checks the invariants.
4. The owner confirms the table and the reassignments.
5. The hub increments `topology_rev` and writes the links.
6. In one `TOPOLOGY-REV` message per affected member, the hub sends that member's new inbound and outbound links and the items it now holds.
7. Every in-flight item gets a new holder or an explicit hold. Nothing is dropped silently.

After the new revision, a message on a link that no longer exists goes to the hub. A topology change alone does not change `contract_rev`. Refreeze only when contract scope or edges change.

## Sessions in an agent multiplexer

This section applies when the route is an agent multiplexer: a host that runs many agent sessions, can address them, and can open worktrees for them. With the optional driver primitives `provision` and `activity` ([routing/DRIVER-CONTRACT.md](routing/DRIVER-CONTRACT.md)):

- In `star`, the hub is a session of its own, in a worktree or folder of its own, away from product checkouts. The campaign directory sits outside every product repository, so provenance, scratch and group records never enter a product.
- Each hub worker (maker or checker) is a separate session in the hub's workspace, not an in-process subagent. Its transcript stays inspectable, and a checker never shares context with its maker.
- Each lead and implementer works in its own worktree on its own branch. Executors get their own worktrees when they write.
- The harness, model and effort of each role are the owner's choice. Record them per member in `GROUP-STATE.toml`; the protocol does not fix them.

A route without `provision` cannot create sessions. Then use `pair` with the invoker as hub, or have the owner open the missing sessions, and record which. A route without `activity` takes liveness from deliveries and commits only.
