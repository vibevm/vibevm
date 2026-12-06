---
name: vibespeckit-to-speckit
description: "[Transition] Preview and remove only receipt-backed enhanced tools; preserve Spec Kit features and native norms."
---

# Detach enhanced tools only; native norms remain

Print the recovery route **before** proposing any removal: open `skills/vibespeckit-to-speckit/SKILL.md` directly in the trusted, available external `flow:org.vibevm.speckit/vibespeckit` version `1.0.1` provider. Pass the same explicit target, source root and external target-bound evidence as attach. This works without a target loader. Verify that provider now, while the projected skill is still available. If there is no local projection, use that exact external provider or stop. Absence of a projection, package or CLI is never proof of ownership. Do not fetch a classic dependency or install upstream software to exit.

Read-only preview first. Say “detach enhanced tools only; native norms remain”. Name retained feature directories, `.specify/feature.json`, custom presets, scripts, contracts, integration choices, unknowns, authored boot, shared tools and every graduated capability/native authority decision. Scan both foreign trees without following symlinks. Never write there, even temporarily. Report changes since attach as user work, not damage to repair. List other consumers of every candidate (source registrations, projections, mirror, bindings, unfinished work and shared dependencies). If usage or provenance cannot be established, retain it and say why.

## Attachment journal (schema 1)

Write TOML with `schema = 1`, `provider = "flow:org.vibevm.speckit/vibespeckit"`, `version = "1.0.1"`, `target` (exact canonical node path), and `state = "incomplete"` or `"complete"`. Ordered `[[entry]]` rows carry `path` (contained normalized relative path), `kind` (`file` or `directory`), `mode` (permission bits), `class` (`owned`, `borrowed` or `shared`), `operation` (`splice`, `create`, `mkdir`, `project` or `keep`), `pre` and `post` (lowercase SHA-256 of exact file bytes, or `absent`; for a present directory hash the empty byte string and verify kind/mode separately). For `splice`, additionally store `before_hex`, `after_hex` (exact replaced/replacement spans; `""` means zero bytes) and `left_hex`, `right_hex` (adjacent anchors). Require a unique anchored match before and after the edit, not a line number; use an empty boundary anchor only when the other context uniquely locates the span. For each managed output record `receipt` (relative receipt path) and `receipt_sha256` from the target-bound rehearsal, including on the receipt's own row; `agent` identifies the approved logical alias. The project ledger `.vibe/package-skills.toml` may be shared: record its preimage and predicted full postimage, but own only the new provider/skill/physical-target claim. Match the absolute target path encoded by the CLI: rebase only physical target fields from shadow to target, never arbitrary receipt text. Never unlink a shared ledger; permit its owner CLI to change only the approved claim, and verify all unrelated claims survive byte-for-byte. Journal parent directories created for publication are `mkdir` entries; journal bytes themselves are publication metadata, not a self-hash entry.

## Check the evidence before suggesting commands

Compare `.vibe/attachments/vibespeckit.toml` byte-for-byte to the independent approved journal in the external evidence directory. Never replace a foreign record. If both are absent report no receipted work; if either is missing, partial, mismatched, invalid or for another target, retain and explain. An `incomplete` journal is not permission to finish or undo anything. Report all ambiguous paths, preserving both journals and files as found. Compare current bytes with both pre/post images in a separate reconciliation preview; only a new explicit recovery decision can change an interrupted target.

This loader-free preflight takes absolute `TARGET EVIDENCE_FILE` arguments. Run the block with `python3 -I -B - TARGET EVIDENCE_FILE` (Python 3.11+). Inventory no-follow first and hold exclusive access throughout. Evidence must be the operator's **independently trusted** copy outside TARGET, not a copy supplied by the target. A `review` result starts the ownership and shared-use checks below; it does not authorize removal.

```python
import json, stat, sys, tomllib
from pathlib import Path

root, evidence = map(Path, sys.argv[1:])
journal = root / '.vibe/attachments/vibespeckit.toml'
def inspect():
    if not all(p.is_absolute() and p == p.resolve(strict=False) for p in (root, journal, evidence)) or evidence.is_relative_to(root):
        return {'retain': 'unsafe root or evidence'}
    if not journal.exists() and not evidence.exists():
        return {'unchanged': 'no attachment evidence'}
    if not all(p.is_file() and stat.S_ISREG(p.lstat().st_mode) for p in (evidence, journal)):
        return {'retain': 'partial or missing evidence'}
    data = journal.read_bytes()
    if evidence.read_bytes() != data:
        return {'retain': 'evidence mismatch'}
    j = tomllib.loads(data.decode())
    if (j['schema'], j['provider'], j['version'], j['target']) != (1, 'flow:org.vibevm.speckit/vibespeckit', '1.0.1', str(root)):
        return {'retain': 'wrong attachment identity'}
    paths = [r['path'] for r in j['entry'] if r['class'] == 'owned']
    if j['state'] == 'incomplete':
        return {'incomplete': paths}
    if j['state'] != 'complete':
        return {'retain': 'unknown journal state'}
    return {'review': paths}
try:
    print(json.dumps(inspect()))
except (OSError, ValueError, RuntimeError, TypeError, KeyError) as err:
    print(json.dumps({'retain': str(err)}))
```

Validate all rows against schema 1 and the external approved inventory. Reject unsafe paths, link/reparse ancestors, aliases, contradictory operations and unknowns. Keep borrowed and shared input even if it matches perfectly. For owned files compare kind, mode, postimage and receipt. Check the entire managed selection against both its recorded receipt path/hash and the receipt's named files; check any introduced children before removing a directory. Retain the whole projection on missing/partial receipt, user edits, new consumers or ambiguity. A directory qualifies only if all remaining contents are individually approved for removal: use empty-directory removal last, never a recursive delete. Do not edit an installation lock/cache by inference or run a blanket reinstall/uninstall.

For a single projected card, compare the ordinary CLI receipt to the independent journal before invoking even a named uninstall. Given a verified link-free projection root, use this check on the whole group. `False` retains the entire group and its receipt. A caller must separately establish no shared use and verify every recorded directory mode.

```python
import hashlib, tomllib

def projection_matches(root, rows, name):
    if not rows or any(r['class'] != 'owned' for r in rows if r['path'] != r['receipt']):
        return False
    try:
        receipt = root / rows[0]['receipt']
        data = receipt.read_bytes()
        digest = hashlib.sha256(data).hexdigest()
        if any(root / r['receipt'] != receipt or r['receipt_sha256'] != digest for r in rows):
            return False
        parsed = tomllib.loads(data.decode())
        if parsed['schema'] != 4 or 'applying' in parsed or receipt != root / '.vibe/package-skills.toml':
            return False
        group, = (b for b in parsed['binding'] if b['skill'] == name and b['provider'] == 'org.vibevm.speckit/vibespeckit')
        owned_dir, = (r for r in rows if r['kind'] == 'directory' and r['path'].endswith('/' + name))
        body = root / owned_dir['path']
        target, = (t for t in group['target'] if t['path'] == body.as_posix())
        if target['agents'] != [owned_dir['agent']]:
            return False
        expected = {root / r['path']: r['post'] for r in rows if r['kind'] == 'file' and root / r['path'] != receipt}
        claims = {body / f['path']: f['sha256'].removeprefix('sha256:') for f in target['file']}
        if claims != expected or len(claims) != len(target['file']):
            return False
        actual = set(body.rglob('*'))
        if actual != {root / r['path'] for r in rows} - {body, receipt}:
            return False
        return all(hashlib.sha256(p.read_bytes()).hexdigest() == h for p, h in expected.items())
    except (OSError, KeyError, TypeError, ValueError):
        return False
```

For an owned `splice` in an otherwise edited manifest, use the following byte operation. Give it the current bytes and the approved row, **after** verifying identity/mode, unique registration semantics and absence of other consumers. `None` means retain and report. On success review the exact resulting bytes; this never parses and reprints the file. Do not apply a splice to any other path or use a text fallback. Recheck the file immediately before atomic replacement and preserve mode, BOM, newlines and unrelated later edits.

```python
def restore_span(current, row):
    left, span, right, prior = (bytes.fromhex(row[k]) for k in
        ('left_hex', 'after_hex', 'right_hex', 'before_hex'))
    needle = left + span + right
    pos = current.find(needle)
    if not (left or right) or pos < 0 or current.find(needle, pos + 1) != -1:
        return None
    start = pos + len(left)
    return current[:start] + prior + current[start + len(span):]
```

After the owner approves the exact removal set, repeat every check under exclusive access. First preserve a durable external copy of the complete plan; durably record detach-in-progress by publishing the `incomplete` state in both journals before the first removal. On interruption retain both for reconciliation. For an approved project-scoped managed projection preview and remove **one exact name and agent**, while that name still resolves to this provider at the target. Use no other command if this fails:

```text
vibe --offline skill uninstall --path NODE --skill NAME --agent AGENT --scope project --dry-run
vibe --offline skill uninstall --path NODE --skill NAME --agent AGENT --scope project --yes
```

Remove other owned projections first, then the running reverse entry **last among the tools**, using the external card for the remaining journal work. Only then reverse unshared owned source/requirement fragments or generated output; never remove a declaration needed by a retained tool. Compare every result with the approved inverse, including preserved foreign bytes and modes/links. For partial cleanup leave outstanding rows and evidence for reconciliation; never claim completion. After fully verified cleanup archive the final evidence externally as detached, remove only the verified journal and its newly empty owned parents, and flush changed parents. A repeat with no active journal/evidence changes nothing. No fold, pin, closure, native rollback, or upstream install is involved.
