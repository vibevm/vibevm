---
name: speckit-to-vibespeckit
description: "[Transition] Preview and attach selected enhanced tools to an existing Spec Kit checkout on explicit request."
---

# Preview before installing anything

Open this file directly from an already available, trusted `flow:org.vibevm.speckit/vibespeckit` **1.0.0** provider outside the target. Check its manifest identity and approved pin. No loader, target manifest, network, `specify init` or target installation is needed for discovery. If the provider is unavailable, stop. Ask for the exact target node, source root containing `specs/` and `.specify/`, desired mount and projection scope. Never infer them from the active feature, branch or working directory. Opening this card, installation, reinstall and router discovery do not authorize a migration.

First inventory the explicit roots read-only. This Python 3 probe takes `TARGET SOURCE` as two absolute arguments. Run the block with `python3 -I -B - TARGET SOURCE` from outside the target. It reports paths relative to TARGET, kinds, permission bits and file hashes or link text, including empty directories. Reject aliased roots and out-of-target sources; never traverse symlinks or junctions, special files, or run scripts found in the inventory.

```python
import hashlib, json, os, stat, sys
from pathlib import Path

target, source = map(Path, sys.argv[1:])
for p in (target, source):
    if not p.is_absolute() or p != p.resolve(strict=True) or not p.is_dir():
        sys.exit('require explicit, real directory: ' + str(p))
source.relative_to(target)
rows = {}
def visit(p):
    s = p.lstat()
    name = p.relative_to(target).as_posix()
    if stat.S_ISLNK(s.st_mode):
        kind, value = 'link', os.readlink(p)
    elif getattr(s, 'st_file_attributes', 0) & 0x400:
        kind, value = 'reparse', None
    elif stat.S_ISDIR(s.st_mode):
        kind, value = 'directory', None
        for child in sorted(p.iterdir()):
            visit(child)
    elif stat.S_ISREG(s.st_mode):
        kind = 'file'
        with p.open('rb') as f:
            digest = hashlib.sha256()
            for chunk in iter(lambda: f.read(65536), b''):
                digest.update(chunk)
        value = digest.hexdigest()
    else:
        kind, value = 'unknown', None
    rows[name] = [kind, stat.S_IMODE(s.st_mode), value]
visit(target)
print(json.dumps(rows, sort_keys=True))
```

Identify the upstream pointer `.specify/feature.json`, init options, integration commands, templates, scripts, extensions, presets, opaque contracts and unknowns. Keep these, authored boot, and other teams' projections/receipts. Inspect actual manifests and receipt bytes. For a project and source at its root the candidate registration is:

```toml
[[project.sources]]
directory = "."
media = "text/markdown"
interpretation = "dialect"
role = "spec"
loading = "scan"
dialect = "speckit"
edition = "1.4"
mount = "speckit"
```

Use the explicit relative directory and approved mount; select `package.sources` only for a package node. Classify each fragment, output and parent as **add** (missing), **borrow** (equivalent, including pre-existing receipt), **shared** (another consumer), **conflict** or **unknown**. A conflicting row/pin, case alias, unsafe path, unmarked mirror or ambiguous provider/skill name blocks its plan, not an invitation to replace it. Unknown ownership is never permission. Neither an optional project binding nor a local binding is required.

## Rehearse and approve

In isolated external provider scratch, rehearse on a disposable no-follow copy with the same project-relative layout, permissions and pinned inputs. Do not copy through a link or invoke a tool on a shadow that could reach live paths; stop if containment or exclusive access cannot be established. For a non-Vibe target propose a minimal manifest with explicit project identity only if requested. For the selected node borrow or propose the exact requirement `"flow:org.vibevm.speckit/vibespeckit" = "=1.0.0"`. Preserve original bytes, BOM, newline style, comments and mode. Never reserialize an existing manifest. No writes, staging, caches or temporary files under `specs/` or `.specify/`, even during application.

Use **only** the commands needed for the selected effects, substituting literal argv (no shell expansion). Resolve `NODE` to the shadow for rehearsal and the approved target for application. `REGISTRY` is an available trusted offline registry. Never install to obtain preview. If a pinned package is already installed, verify its lock and slot; do not reinstall it. Rehearse an install only for a missing requirement/slot; include *all* effects, including lock, generated boot, cache and materializations. Refuse unbounded writes, user scope, hooks, unrelated reconciliation, changed authored boot, or a CLI that cannot confine writes to the approved set.

```text
vibe --offline install --path NODE --registry REGISTRY --assume-yes
vibe --offline skill install --path NODE --skill NAME --agent AGENT --scope project --dry-run
vibe --offline skill install --path NODE --skill NAME --agent AGENT --scope project --yes
vibe --offline dialect sync --path NODE --json
```

Never omit `--skill` to mean one entry. Select mirror generation only if its entire node-scoped effect is requested and its marker/ownership checked. Diff the shadow before/after by path, kind, mode, link and bytes. List the external evidence paths, journal and its parents as well as **every** proposed target write outside the foreign trees, including created directories and individual receipt-managed files. Compare lowered addresses/diagnostics in scratch to intended features. Show bindings and all borrowing explicitly; ask the owner to approve that exact plan, including recovery, before any target mutation.

For repeat attach, run the matching external reverse card's read-only journal preflight first. If it returns `review`, compare the complete journal to the current inventory (including kind, mode, digest and receipts) and the request to the previously approved selection. A verified match is unchanged: do not republish the journal or invoke install/sync. `incomplete` or `retain` blocks even an apparently harmless reattach.

## Attachment journal (schema 1)

Write TOML with `schema = 1`, `provider = "flow:org.vibevm.speckit/vibespeckit"`, `version = "1.0.0"`, `target` (exact canonical node path), and `state = "incomplete"` or `"complete"`. Ordered `[[entry]]` rows carry `path` (contained normalized relative path), `kind` (`file` or `directory`), `mode` (permission bits), `class` (`owned`, `borrowed` or `shared`), `operation` (`splice`, `create`, `mkdir`, `project` or `keep`), `pre` and `post` (lowercase SHA-256 of exact file bytes, or `absent`; for a present directory hash the empty byte string and verify kind/mode separately). For `splice`, additionally store `before_hex`, `after_hex` (exact replaced/replacement spans; `""` means zero bytes) and `left_hex`, `right_hex` (adjacent anchors). Require a unique anchored match before and after the edit, not a line number; use an empty boundary anchor only when the other context uniquely locates the span. For each managed output record `receipt` (relative receipt path) and `receipt_sha256` from the target-bound rehearsal, including on the receipt's own row; `agent` identifies the approved logical alias. The project ledger `.vibe/package-skills.toml` may be shared: record its preimage and predicted full postimage, but own only the new provider/skill/physical-target claim. Match the absolute target path encoded by the CLI: rebase only physical target fields from shadow to target, never arbitrary receipt text. Never unlink a shared ledger; permit its owner CLI to change only the approved claim, and verify all unrelated claims survive byte-for-byte. Journal parent directories created for publication are `mkdir` entries; journal bytes themselves are publication metadata, not a self-hash entry.

For publishing an already validated plan, these primitives take a `Path` and the approved TOML bytes. Use `exclusive` for each initial copy, `replace_owned` only after verifying ownership and the exact prior bytes. These examples assume a filesystem with directory fsync, a trusted, link-free parent and exclusive access. Otherwise use a verified equivalent or decline application.

```python
import os, tempfile
from pathlib import Path

def flush_dir(directory):
    fd = os.open(directory, os.O_RDONLY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)

def exclusive(path, data):
    with path.open('xb') as f:
        f.write(data)
        f.flush()
        os.fsync(f.fileno())
    flush_dir(path.parent)

def replace_owned(path, expected, data):
    if path.is_symlink() or path.read_bytes() != expected:
        raise ValueError('preimage drift: ' + str(path))
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as f:
        tmp = Path(f.name)
        try:
            os.chmod(tmp, path.stat().st_mode & 0o7777)
            f.write(data)
            f.flush()
            os.fsync(f.fileno())
        except BaseException:
            tmp.unlink()
            raise
    try:
        os.replace(tmp, path)
        flush_dir(path.parent)
    finally:
        tmp.unlink(missing_ok=True)
```

For approved missing journal parents, publish in the following order. `journal` and `evidence` are the exact reviewed paths, `data` the serialized incomplete plan, `parents` only its approved absent directories from outermost inward. Never use a recursive create that silently borrows unexpected paths.

```python
def publish(evidence, journal, data, parents):
    exclusive(evidence, data)
    for directory in parents:
        directory.mkdir()
        flush_dir(directory.parent)
    exclusive(journal, data)
    if evidence.read_bytes() != data or journal.read_bytes() != data:
        raise ValueError('incomplete publication')
```

1. Hold exclusive target access. Read both journal locations first. With an existing incomplete journal stop for reconciliation and name ambiguous paths. Never replace a foreign record. With a matching complete plan, verify current owned postimages, receipt identities and shared use; report unchanged without writing, or report drift. An absent target journal alongside outstanding external evidence is **not** a fresh attach.
2. Recheck all approved preimages, permissions, containment, link-free write ancestors and namespace/mount collisions. Persist the approved incomplete bytes with exclusive creation in external provider evidence bound to this target. Flush the file and its parent. Only now create the approved missing journal parents (flush their parents); exclusively create `.vibe/attachments/vibespeckit.toml`, write identical bytes, flush file and parent, then compare the two. Failure, partial publication or another journal means stop, retain evidence, do not change registration. Use a platform-supported durable equivalent or stop if unavailable.
3. Apply only owned entries, in order. The first registration splice replaces **only** the approved preimage span. Before each operation recheck its input and dependencies. For writes use durable exclusive creation or a same-directory atomic replacement preserving mode; don't edit a hard-linked file in place. Apply grouped CLI effects only if all their preimages still match. Borrowed/shared entries are observations, never commands. On any failure keep the incomplete journal; do not automatically roll back.
4. Re-read all planned postimages, kinds, modes, managed receipts, bindings and retained upstream inventory. Only after they match, atomically replace the owned journal with the same rows and `state = "complete"`; flush file and parent. Mark external evidence complete durably too. If the two disagree, reconcile explicitly. For exit open `vibespeckit-to-speckit` while this provider remains available. No graduation or native authority decision is part of this transition.
