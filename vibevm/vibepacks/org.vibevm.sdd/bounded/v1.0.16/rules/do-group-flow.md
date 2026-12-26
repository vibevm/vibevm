# Group flow: makers, checkers, packets and liveness

Read with [Multi-party group delivery](do-group.md) and [Group topology](do-group-topology.md). This page covers how work moves between members once the topology is bound. Records are in [do-group.templates.md](do-group.templates.md).

## Maker and checker

Every deliverable that gates the product has a maker and a checker. That covers spec rounds, status rounds, code rounds and packets.

- The checker is a different session from the maker and shares none of its context. Use a different model family when one is available.
- The brief is a file and the report is a file. The reply carries the report's SHA-256 and a verdict. The verdict is `ready` or `send-back`, and a send-back lists numbered items.
- A recheck covers the send-back items and whatever they touch. A passed check is not run again without a stated reason.
- A maker never checks its own work. A checker's verdict is evidence; acceptance belongs to the receiving lead.

## Packets

A packet is a directory with these files:

- `README.md`: what changes, the base revision or revisions, the classification, counts before and after, and open items;
- `SHA256SUMS` over every other file;
- the patch or patches;
- the supporting data.

**Receiving a packet:**

1. Verify the sums.
2. Check that the patch applies at the named base and at the current head.
3. Classify the change from the diff itself, not from the README: status only, normative text, new or retired units, or code.
4. Accept the packet, or return it with numbered items.

**Landing a packet:** the lander applies the accepted packet byte for byte as one commit, with no other edits, and runs the repository's checks. It then reports the commit SHA. The acceptor or the hub byte-checks the landed files against the patch applied to its base.

## Rulings

When the hub settles a question of interpretation, it records a ruling with these fields:

- an id such as `Q1`;
- one paragraph of text;
- the date;
- its effect.

The ruling is announced as an amendment with the next packet. It applies from then on and is re-applied to earlier work in the next round. Keep the rulings register in the campaign directory. A ruling that would change owner scope is an owner gate, not a ruling.

## Ratchet

Every status round publishes counts per status, plus `lowered: N` with a reason for each lowered item. A lowered item without a reason fails the check.

## Evidence at a commit

Checks run at a named commit in a clean tree. A run over uncommitted changes is not evidence. Every report names its commit.

## Flow and liveness

- **Review is asynchronous.** While a round is being checked, its maker continues with the next independent stage. It waits only when the next stage depends on the verdict. Rulings and send-backs are folded in as they arrive.
- **Checks run in parallel.** The hub may run independent checks at the same time. It serializes only checks over the same files.
- **Status board.** The hub keeps a status board in the campaign directory. For each member it shows the state, the last commit or delivery with its time, and what or whom the member waits on. Update it at every delivery.
- **Stall.** The hub acts when a member or edge shows no delivery and no commit for longer than the wave's stall threshold and is not explicitly waiting on the owner. The default threshold during active work is 30 minutes.
  1. The hub probes the member.
  2. If the member waits on another member, the hub nudges that member.
  3. If the member is still blocked, the hub tells the owner and names the dependency.

  The hub never clears a stall by doing the member's work.
- **Waiting members speak up.** A member with nothing to do because of a dependency tells the hub so. It does not idle silently.

## Messages

Keep messages short and self-contained. Put large content in a file and reference it with its SHA-256. Some transports drop an over-length body without an error, so check the length against the driver's limit before sending.
