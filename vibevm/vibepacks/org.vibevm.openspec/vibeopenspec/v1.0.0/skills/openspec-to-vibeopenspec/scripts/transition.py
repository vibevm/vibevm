"""Preview and journal an explicit, local OpenSpec tooling transition (Python 3.11+)."""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import tomllib

GROUP, NAME, VERSION = 'org.vibevm.openspec', 'vibeopenspec', '1.0.0'
COORD = f'{GROUP}/{NAME}'
KEY = f'flow:{COORD}'
SLOT = f'vibevm/vibedeps/{GROUP}.{NAME}/{VERSION}'
MIRROR = 'vibevm/vibespecs/openspec'
BINDING = 'vibeopenspec.project.md'
RECEIPT = '.vibe/openspec-attach.json'
ROW = dict(directory='openspec', mount='openspec', media='text/markdown',
           interpretation='dialect', dialect='openspec', edition='2.2', role='spec', loading='scan')
DIR = 'directory'


def require(ok, message):
    if not ok:
        raise ValueError(message)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def packed(obj):
    return json.dumps(obj, sort_keys=True, separators=(',', ':')).encode()


def plain(path):
    """Reject symlinks including dangling links and linked ancestors."""
    path = Path(path).absolute()
    require(path == path.resolve(), f'aliased path: {path}')
    return path


def state(path):
    path = plain(path)
    if not path.exists():
        return None
    if path.is_dir():
        return DIR
    require(path.is_file(), f'not a regular file: {path}')
    return digest(path.read_bytes())


def inventory(root):
    require(state(root) == DIR, f'not a directory: {root}')
    return {p.relative_to(root).as_posix(): state(p) for p in sorted(root.rglob('*'))}


def read_toml(path):
    with path.open('rb') as stream:
        return tomllib.load(stream)


def project_manifest(target):
    path = target / 'vibe.toml'
    old = path.read_bytes() if state(path) else b''
    if not path.exists():
        name = target.name
        require(re.fullmatch(r'[a-zA-Z0-9][a-zA-Z0-9_-]*', name),
                'supply a project manifest with an explicit project identity')
        old = f'[project]\ngroup="local"\nname={json.dumps(name)}\nversion="0.1.0"\n'.encode()
    doc = tomllib.loads(old.decode())
    project = doc.get('project', {})
    require(project.get('name') and project.get('version') and 'package' not in doc,
            'expected a project manifest')
    rows = project.get('sources', [])
    matching = [r for r in rows if r.get('dialect') == 'openspec' or
                Path(r['directory']) == Path('openspec') or r.get('mount') == 'openspec']
    require(not matching or matching == [ROW], 'ambiguous or conflicting OpenSpec source row')
    deps = doc.get('requires', {}).get('packages', {})
    matches = [k for k in deps if k.split(':')[-1] == COORD]
    require(not matches or (len(matches) == 1 and matches[0] in (KEY, COORD) and
            deps[matches[0]] == f'={VERSION}'), 'conflicting provider constraint')
    text = old.decode()
    if not matching:
        text += '\n[[project.sources]]\n' + ''.join(f'{k} = {json.dumps(v)}\n' for k,v in ROW.items())
    if not matches:
        line = f'"{KEY}" = "={VERSION}"\n'
        if 'packages' in doc.get('requires', {}):
            header = re.search(r'(?m)^\s*\[requires\.packages\][ \t]*(?:#[^\n]*)?\r?$', text)
            require(header, 'cannot safely extend inline requires.packages')
            text = text[:header.end()] + '\n' + line + text[header.end():]
        else:
            text += '\n[requires.packages]\n' + line
    # Reparse and compare the entire semantic delta; a header-looking comment or
    # multiline string is never an insertion point for a dependency.
    if not matching:
        project.setdefault('sources', []).append(ROW)
    if not matches:
        doc.setdefault('requires', {}).setdefault('packages', {})[KEY] = f'={VERSION}'
    require(tomllib.loads(text) == doc, 'unsafe manifest edit')
    return text.encode(), project, matches[0] if matches else KEY


def register_lock(target, generated, key):
    """Keep every unrelated package/metadata value. Never re-solve the caller's graph."""
    incoming = tomllib.loads(generated.decode())
    rows = incoming['package']
    require(len(rows) == 1 and identity(rows[0]), 'unexpected provider closure')
    edge = f'{key}@={VERSION}'
    path = target / 'vibe.lock'
    if not state(path):
        # A reproducible staging timestamp: lock metadata, not wall-clock review state.
        text = re.sub(r'(?m)^generated_at = ".*"$', 'generated_at = "1970-01-01T00:00:00Z"', generated.decode(), count=1)
        return text.replace(f'{KEY}@={VERSION}', edge).encode(), False
    original = path.read_bytes()
    text = original.decode()
    lock = tomllib.loads(text)
    matches = [r for r in lock.get('package', []) if (r['group'], r['name']) == (GROUP, NAME)]
    require(not matches or (len(matches) == 1 and identity(matches[0]) and
            matches[0]['content_hash'] == rows[0]['content_hash']), 'locked provider conflict')
    edges = lock['meta'].get('root_dependencies', [])
    relevant = [e for e in edges if e.split('@')[0].split(':')[-1] == COORD]
    require(not relevant or relevant == [edge], 'conflicting locked requirement')
    if not relevant:
        header = re.search(r'(?m)^root_dependencies\s*=\s*\[', text)
        if header:
            text = text[:header.end()] + json.dumps(edge) + ', ' + text[header.end():]
        else:
            text = text.replace('[meta]', '[meta]\nroot_dependencies = [' + json.dumps(edge) + ']', 1)
        lock['meta']['root_dependencies'] = [edge, *edges]
    if not matches:
        text += '\n[[package]]' + generated.decode().split('[[package]]', 1)[1]
        lock.setdefault('package', []).append(rows[0])
    require(tomllib.loads(text) == lock, 'cannot safely extend the existing lock')
    return text.encode(), bool(matches)


def identity(row):
    return all(row.get(k) == v for k,v in dict(group=GROUP, name=NAME, kind='flow', version=VERSION).items())


def run_vibe(binary, stage, home, *args):
    env = {k: os.environ[k] for k in ('SystemRoot', 'WINDIR') if k in os.environ}
    env.update(PATH='', HOME=str(home), USERPROFILE=str(home), VIBE_SETTINGS=str(home/'settings'),
               VIBE_REGISTRY_CACHE=str(home/'cache'), VIBEVM_SEARCH_CACHE_DIR=str(home/'search'),
               XDG_CONFIG_HOME=str(home/'config'), XDG_CACHE_HOME=str(home/'cache'),
               PYTHONDONTWRITEBYTECODE='1')
    run = subprocess.run([binary, *args, '--path', stage], cwd=stage, env=env,
                         stdin=subprocess.DEVNULL, capture_output=True, text=True)
    require(not run.returncode, run.stderr.strip() or 'Vibe refused staged operation')


def rebase_skill_receipt(raw, stage, target, loader, skills):
    text = raw.decode('utf-8')
    doc = tomllib.loads(text)
    require(doc.get('schema') == 4 and 'applying' not in doc, 'unexpected skill receipt schema')
    stage_prefix, target_prefix = stage.as_posix(), target.as_posix()
    expected = {f'{stage_prefix}/{loader}/{name}': f'{target_prefix}/{loader}/{name}' for name in skills}
    seen = set()
    for binding in doc.get('binding', []):
        for entry in binding.get('target', []):
            old = entry.get('path')
            require(old in expected, f'unexpected skill receipt target: {old}')
            seen.add(old)
            entry['path'] = expected[old]
    require(seen == set(expected), 'incomplete skill receipt target set')
    for old, new in expected.items():
        old_line, new_line = f'path = {json.dumps(old)}', f'path = {json.dumps(new)}'
        require(text.count(old_line) == 1, f'cannot uniquely rebase skill receipt path: {old}')
        text = text.replace(old_line, new_line, 1)
    require(stage_prefix not in text and tomllib.loads(text) == doc, 'unsafe skill receipt rebase')
    return text.encode('utf-8')


def effects(target, stage, args, provider, manifest, project, key):
    # Install into an independent consumer: lifecycle, generated agent instructions and
    # updates to unrelated dependencies are not authorized target effects.
    stage.mkdir()
    home = stage.parent/'caller'
    home.mkdir()
    shutil.copytree(args.source, stage/'openspec')
    mini = '[project]\n' + ''.join(f'{k} = {json.dumps(project[k])}\n' for k in
                                   ('group','name','version') if k in project)
    mini += '\n[[project.sources]]\n' + ''.join(f'{k} = {json.dumps(v)}\n' for k,v in ROW.items())
    (stage/'vibe.toml').write_text(mini + f'\n[requires.packages]\n"{KEY}" = "={VERSION}"\n')
    run_vibe(args.vibe_bin, stage, home, 'install', '--offline', '--no-default-registry',
             '--no-prefer-local', '--no-recommends', '--assume-yes', '--registry', args.registry)
    slot = stage/SLOT
    require(identity(read_toml(slot/'vibe.toml')['package']), 'wrong installed provider identity')
    locked = read_toml(stage/'vibe.lock')['package'][0]
    require(locked['source_url'] == provider.as_uri(), 'provider did not resolve from the supplied registry')
    lock, preinstalled = register_lock(target, (stage/'vibe.lock').read_bytes(), key)
    binding = (f'# Enhanced OpenSpec project binding\n\nSource root: `./openspec`\n\n'
               f'Implementation root: `.`\n\nProvider: `{KEY}@{VERSION}`\n\nDialect: `openspec/2.2`\n\n'
               'Task authority: the active change’s portable `tasks.md`.\n\nProject checks: not configured.\n').encode()
    outputs = {'vibe.toml': manifest, 'vibe.lock': lock, BINDING: binding}
    require(not state(target/BINDING) or (target/BINDING).read_bytes() == binding,
            f'authored binding collision: {BINDING}')
    if state(target/SLOT):
        require(preinstalled and inventory(target/SLOT) == inventory(slot), 'occupied provider slot')
    if state(target/MIRROR):
        require(inventory(target/MIRROR) == inventory(stage/MIRROR), 'occupied or stale derived mount')
    require((stage/MIRROR/'LOWERED.toml').is_file(), 'missing owned mirror')
    roots = [SLOT, MIRROR]
    if args.skill:
        # Pin the project-capable loader rather than projecting to every detected agent.
        loader = '.agents/skills'
        for name in args.skill:
            require(not state(target/loader/name), f'occupied projection: {name}')
        require(not state(target/'.vibe/package-skills.toml'), 'existing skill receipt needs independent review')
        run_vibe(args.vibe_bin, stage, home, 'skill', 'install', '--scope', 'project', '--agent', 'codex',
                 '--yes', *(part for name in args.skill for part in ('--skill', name)))
        for name in args.skill:
            root = f'{loader}/{name}'
            require((stage/root/'SKILL.md').is_file(), f'no named project projection: {name}')
            roots.append(root)
        outputs['.vibe/package-skills.toml'] = rebase_skill_receipt(
            (stage/'.vibe/package-skills.toml').read_bytes(), stage, target, loader, args.skill)
    for root in roots:
        outputs[root] = DIR
        for rel, kind in inventory(stage/root).items():
            outputs[f'{root}/{rel}'] = DIR if kind == DIR else (stage/root/rel).read_bytes()
    for name in list(outputs) + [RECEIPT]:
        for parent in Path(name).parents:
            if parent != Path('.'):
                outputs.setdefault(parent.as_posix(), DIR)
    return outputs


def atomic(path, data):
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as stream:
        name = Path(stream.name)
        try:
            stream.write(data)
            stream.flush()
            os.fsync(stream.fileno())
        except BaseException:
            name.unlink(missing_ok=True)
            raise
    try:
        if path.exists():
            os.chmod(name, stat.S_IMODE(path.stat().st_mode))
        os.replace(name, path)
    finally:
        name.unlink(missing_ok=True)


def after(value):
    return DIR if value == DIR else digest(value)


def build_plan(args, inputs, outputs):
    items = []
    for name, value in sorted(outputs.items(), key=lambda kv: (len(Path(kv[0]).parts), kv[0])):
        original = state(args.target/name)
        require(original == after(value) or original is None or
                (name in ('vibe.toml','vibe.lock') and original != DIR), f'collision: {name}')
        items.append(dict(path=name, before=original, after=after(value),
                          ownership='preserved' if original == after(value) else
                          'created' if original is None else 'extended'))
    return dict(schema=1, inputs=inputs, row=ROW, package=f'{KEY}@{VERSION}', binding=BINDING,
                mount=MIRROR, receipt=RECEIPT, items=items)


def start(target, plan, reviewed, outputs):
    journal = dict(plan=plan, digest=reviewed, changes={}, completed=[])
    for item in plan['items']:
        path = item['path']
        if item['ownership'] == 'preserved':
            continue
        change = {}
        if item['before'] is not None:
            change['original'] = base64.b64encode((target/path).read_bytes()).decode()
        if item['after'] != DIR:
            change['desired'] = base64.b64encode(outputs[path]).decode()
        journal['changes'][path] = change
    plain(target/'.vibe').mkdir(exist_ok=True)
    # Exclusive initial claim. A malformed receipt is never taken over.
    with (target/RECEIPT).open('xb') as f:
        f.write(packed(journal))
        f.flush()
        os.fsync(f.fileno())
    return journal


def reconcile(args, inputs, journal):
    plan, reviewed = journal['plan'], journal['digest']
    require(plan['schema'] == 1 and digest(packed(plan)) == reviewed and plan['inputs'] == inputs,
            'receipt or reviewed inputs changed')
    require(args.apply is None or args.apply == reviewed, 'stale review digest')
    completed = set(journal['completed'])
    pending = []
    for item in plan['items']:
        name = item['path']
        path = plain(args.target/name)
        require(path.is_relative_to(args.target) and not path.is_relative_to(args.source) and
                not Path(name).is_absolute() and path != args.target and name != RECEIPT,
                'invalid receipt path')
        actual = state(path)
        require(actual == item['after'] or (actual == item['before'] and name not in completed),
                f'receipted path drift: {name}')
        if item['ownership'] != 'preserved':
            change = journal['changes'][name]
            for k, expected in [('desired',item['after']), ('original',item['before'])]:
                if expected not in (DIR, None):
                    require(digest(base64.b64decode(change[k], validate=True)) == expected,
                            f'damaged receipt evidence: {name}')
        if name not in completed:
            pending.append(item)
    if args.apply:
        for item in pending:
            name = item['path']
            dest = plain(args.target/name)
            actual = state(dest)
            if actual != item['after']:
                require(actual == item['before'], f'drift before publication: {name}')
                if item['after'] == DIR:
                    dest.mkdir()
                else:
                    atomic(dest, base64.b64decode(journal['changes'][name]['desired']))
                require(state(dest) == item['after'], f'publication failed: {name}')
            journal['completed'].append(name)
            atomic(args.target/RECEIPT, packed(journal))
    return dict(plan=plan, digest=reviewed, status='complete' if not pending or args.apply else 'pending')


def transition_inputs(args):
    require(args.vibe_bin.is_absolute(), '--vibe-bin must be absolute')
    for k in ('target','source','vibe_bin','registry'):
        setattr(args, k, plain(getattr(args,k)))
    target, registry = args.target, args.registry
    require(args.vibe_bin.is_file() and os.access(args.vibe_bin, os.X_OK), 'unusable Vibe executable')
    require(target.is_dir() and args.source == target/'openspec' and args.source.is_dir(),
            'source must be the target’s existing openspec directory')
    require(not registry.is_relative_to(target) and not target.is_relative_to(registry) and
            not args.vibe_bin.is_relative_to(target), 'catalogue and executable must be outside the target')
    provider = plain(registry/GROUP/NAME/f'v{VERSION}')
    catalogue = inventory(provider)
    manifest = read_toml(provider/'vibe.toml')
    require(identity(manifest['package']), 'unexpected catalogue identity')
    args.skill = sorted(set(args.skill))
    declared = {s['name'] for s in manifest.get('skill', [])}
    require(all(re.fullmatch(r'[a-z0-9][a-z0-9-]*', s) and s in declared for s in args.skill),
            'unknown selected skill')
    inputs = dict(target=str(target), source=str(args.source), registry=str(registry),
                  executable=str(args.vibe_bin), skills=args.skill, provider=digest(packed(catalogue)),
                  authored=digest(packed(inventory(args.source))))
    with args.vibe_bin.open('rb') as stream:
        inputs['binary'] = hashlib.file_digest(stream, 'sha256').hexdigest()
    return provider, inputs


def attach(args):
    provider, inputs = transition_inputs(args)
    target = args.target
    if state(target/RECEIPT):
        journal = json.loads((target/RECEIPT).read_bytes())
        require('detach' not in journal, 'detach in progress')
        return reconcile(args, inputs, journal)
    data, project, key = project_manifest(target)
    scratch = plain(Path(tempfile.gettempdir()))
    require(not scratch.is_relative_to(target), 'scratch directory must be outside target')
    with tempfile.TemporaryDirectory(dir=scratch) as work:
        outputs = effects(target, Path(work)/'consumer', args, provider, data, project, key)
        plan = build_plan(args, inputs, outputs)
        reviewed = digest(packed(plan))
        if args.apply is None:
            return dict(plan=plan, digest=reviewed, status='preview')
        require(args.apply == reviewed, 'stale review digest')
        journal = start(target, plan, reviewed, outputs)
        return reconcile(args, inputs, journal)


HELPER = 'skills/openspec-to-vibeopenspec/scripts/transition.py'
LEDGER = '.vibe/package-skills.toml'
PROJECTIONS = '.agents/skills'


def receipt_items(args, journal, inputs):
    plan = journal['plan']
    require(plan['schema'] == 1 and digest(packed(plan)) == journal['digest'] and
            (plan['row'], plan['package'], plan['binding'], plan['mount'], plan['receipt']) ==
            (ROW, f'{KEY}@{VERSION}', BINDING, MIRROR, RECEIPT), 'damaged attach plan')
    original = plan['inputs']
    for key in ('target', 'source', 'provider', 'executable', 'binary'):
        require(original[key] == inputs[key], f'receipt {key} mismatch')
    skills = original['skills']
    require(all(re.fullmatch(r'[a-z0-9][a-z0-9-]*', s) for s in skills), 'invalid projection name')
    trees = [SLOT, MIRROR, *(f'{PROJECTIONS}/{s}' for s in skills)]
    files = {'vibe.toml', 'vibe.lock', BINDING}
    if skills:
        files.add(LEDGER)
    parents = {p.as_posix() for n in [*trees, RECEIPT] for p in Path(n).parents if p != Path('.')}
    items = {}
    for row in plan['items']:
        n, before, end = row['path'], row['before'], row['after']
        path = Path(n)
        require(n not in items and not path.is_absolute() and '..' not in path.parts and
                path.as_posix() == n and (n in parents | files or any(path.is_relative_to(t) for t in trees)),
                f'invalid receipt path: {n}')
        for value in (before, end):
            require(value in (None, DIR) or re.fullmatch('[a-f0-9]{64}', value), 'invalid receipt hash')
        require(end is not None and (n not in parents or end == DIR), 'invalid receipt type')
        ownership = 'preserved' if before == end else 'created' if before is None else 'extended'
        require(row['ownership'] == ownership and (ownership != 'extended' or n in ('vibe.toml', 'vibe.lock')),
                f'invalid receipt ownership: {n}')
        if ownership != 'preserved':
            evidence = journal['changes'][n]
            for k, expected in [('desired', end), ('original', before)]:
                if expected not in (DIR, None):
                    require(digest(base64.b64decode(evidence[k], validate=True)) == expected,
                            f'damaged receipt evidence: {n}')
        items[n] = row
    require(files | parents | set(trees) <= items.keys() and
            sorted(journal['completed']) == sorted(items), 'incomplete attach receipt')
    return items, skills


def registration_users(target, journal, items):
    # A preserved registration, or one we cannot restore exactly, may still need
    # its files. Consult the registration which will survive, not the attached one.
    shared = {}
    for name in ('vibe.toml', 'vibe.lock'):
        row = items[name]
        actual = state(target/name)
        if actual is None:
            continue
        if actual == DIR:
            shared.update({SLOT: name, MIRROR: name})
            continue
        if actual == row['after'] and row['ownership'] != 'preserved':
            if row['before'] is None:
                continue
            data = base64.b64decode(journal['changes'][name]['original'])
        else:
            data = (target/name).read_bytes()
        try:
            doc = tomllib.loads(data.decode())
            if name == 'vibe.toml':
                if any(k.split(':')[-1] == COORD for k in doc.get('requires', {}).get('packages', {})):
                    shared[SLOT] = name
                if any(r.get('mount') == 'openspec' for r in doc.get('project', {}).get('sources', [])):
                    shared[MIRROR] = name
            elif any(identity(row) or any(dep.split('@')[0].split(':')[-1] == COORD
                     for dep in row.get('dependencies', [])) for row in doc.get('package', [])):
                shared[SLOT] = name
        except (ValueError, AttributeError, TypeError):
            shared.update({SLOT: name, MIRROR: name})
    return shared


def removal_order(name):
    path = Path(name)
    # Consume other projections first, the invoking projection last, then its
    # receipt, provider and project scaffolding. Within each tree, leaves first.
    group = (1 if path.is_relative_to(f'{PROJECTIONS}/vibeopenspec-to-openspec') else 0
             ) if path.is_relative_to(PROJECTIONS) and name != PROJECTIONS else 2
    return group, -len(path.parts), name


def removal_plan(args, journal, items, inputs, skills, recovery):
    target = args.target
    shared = registration_users(target, journal, items)
    if skills:
        uncertain = None
        if state(target/LEDGER) not in (None, items[LEDGER]['after']):
            uncertain = LEDGER
        for skill in skills:
            tree = f'{PROJECTIONS}/{skill}'
            if state(target/tree) == DIR:
                for child in (target/tree).rglob('*'):
                    rel = child.relative_to(target).as_posix()
                    if rel not in items or state(child) != items[rel]['after']:
                        uncertain = rel
                        break
        if uncertain:
            shared[PROJECTIONS] = shared[SLOT] = shared[LEDGER] = uncertain
    retained, rows = set(), []
    for n in sorted(items, key=removal_order):
        item, path = items[n], target/n
        actual = state(path)
        reason = None
        if item['ownership'] == 'preserved':
            reason = 'preexisting'
        elif actual == item['before']:
            action = 'already removed'
        elif actual is None:
            reason = 'removed independently; original not restored'
        elif actual != item['after']:
            reason = 'changed'
        elif owner := next((owner for tree, owner in shared.items() if Path(n).is_relative_to(tree)), None):
            reason = f'shared by {owner}'
        elif actual == DIR:
            for child in sorted(path.iterdir()):
                rel = child.relative_to(target).as_posix()
                if rel != RECEIPT and (rel not in items or rel in retained):
                    reason = f'contains {rel}'
                    break
            action = 'remove'
        else:
            action = 'restore' if item['before'] is not None else 'remove'
        if reason:
            retained.add(n)
            action = 'retain'
        rows.append(dict(path=n, observed=actual, action=action, reason=reason))
    return dict(attach=journal['digest'], inputs=inputs, recovery=recovery, items=rows)


def known_export_metadata(name, data):
    """Only exclude records of the known edition at their defined locations."""
    parts = Path(name).parts
    archived = len(parts) == 4 and parts[:2] == ('changes', 'archive')
    active = len(parts) == 3 and parts[0] == 'changes' and parts[1] != 'archive'
    pin = (active or archived) and parts[-1] == 'vibe-change.toml'
    if not pin and not (archived and parts[-1] == 'closure.toml'):
        return False
    try:
        doc = tomllib.loads(data.decode('utf-8'))
    except ValueError:
        return False
    if type(doc.get('schema')) is not int or doc['schema'] != 1:
        return False

    def sha(value):
        return isinstance(value, str) and re.fullmatch(r'sha256:[0-9a-f]{64}', value)

    if pin:
        if doc.keys() - {'schema', 'recipe', 'pin'} or doc.get('recipe') != 'openspec/2.2#1':
            return False
        rows = doc.get('pin', [])
        seen = set()
        if not isinstance(rows, list):
            return False
        for row in rows:
            if not isinstance(row, dict) or row.keys() != {'class', 'key', 'base', 'capability'}:
                return False
            if not all(isinstance(v, str) and v for v in row.values()):
                return False
            key = row['capability'], row['class'], row['key']
            if key in seen or not ((key[1] == 'add' and row['base'] == 'absent') or
                                   (key[1] in ('remove', 'replace', 'rename') and sha(row['base']))):
                return False
            seen.add(key)
        return True
    if doc.keys() - {'schema', 'change', 'delta_identity', 'operation'} or not sha(doc.get('delta_identity')):
        return False
    if doc.get('change') != re.sub(r'^\d{4}-\d{2}-\d{2}-', '', parts[-2]):
        return False
    rows = doc.get('operation', [])
    return isinstance(rows, list) and all(
        isinstance(row, dict) and not row.keys() - {'id', 'target', 'base', 'result'} and
        all(isinstance(row.get(k), str) and row[k] for k in ('id', 'target')) and
        ('base' not in row or row['base'] == 'absent' or sha(row['base'])) and
        ('result' not in row or sha(row['result'])) for row in rows)


def export_destination(args):
    require('..' not in args.pristine_export.parts, 'parent traversal in export path')
    dest = plain(args.pristine_export)
    require(not os.path.lexists(dest) and plain(dest.parent).is_dir(),
            'export needs a new path in an existing directory')
    for protected in (args.target, args.registry, args.vibe_bin):
        require(not dest.is_relative_to(protected) and not protected.is_relative_to(dest),
                f'overlapping export: {dest}')
    parent = dest.parent.stat()
    return dest, (parent.st_dev, parent.st_ino)


def pristine_export(args, inputs, attach_digest):
    dest, parent = export_destination(args)
    copy, omit, payload = {}, {}, {}

    def visit(directory):
        for path in sorted(plain(directory).iterdir()):
            kind = plain(path).lstat().st_mode
            name = path.relative_to(args.source).as_posix()
            if stat.S_ISDIR(kind):
                copy[name] = DIR
                visit(path)
                continue
            require(stat.S_ISREG(kind), f'not a regular export file: {name}')
            data = path.read_bytes()
            if known_export_metadata(name, data):
                omit[name] = digest(data)
            else:
                copy[name] = digest(data)
                if args.apply is not None:
                    payload[name] = data

    visit(args.source)
    require(digest(packed(copy | omit)) == inputs['authored'], 'source changed during export scan')
    plan = dict(operation='pristine-export', inputs=inputs, attach=attach_digest, output=str(dest),
                parent_identity=parent, copy=copy, omit=omit)
    reviewed = digest(packed(plan))
    if args.apply is None:
        return dict(status='preview', plan=plan, digest=reviewed)
    require(args.apply == reviewed, 'stale export digest')
    require(export_destination(args) == (dest, parent), 'export destination changed during review')
    # Exclusive publication, never an install/uninstall. All bytes were checked before mkdir.
    dest.mkdir(mode=0o700)
    for name, kind in copy.items():
        path = plain(dest/name)
        if kind == DIR:
            path.mkdir()
        else:
            with path.open('xb') as stream:
                stream.write(payload[name])
    return dict(status='complete', plan=plan, digest=reviewed)


def detach(args):
    provider, inputs = transition_inputs(args)
    recovery = plain(provider/HELPER)
    require(recovery.is_file(), 'no independent pinned recovery helper')
    target, receipt = args.target, plain(args.target/RECEIPT)
    if not receipt.exists():
        require(not any((target/n).exists() for n in (BINDING, SLOT, MIRROR)), 'missing attach receipt')
        require(args.pristine_export is None, 'export requires the bound attach receipt')
        return dict(status='already detached', retained=[], recovery=str(recovery))
    journal = json.loads(receipt.read_bytes())
    items, skills = receipt_items(args, journal, inputs)
    # Graph authority is explicit. Never discover a private graph. The coordinator
    # supplies the expected portable digest from the independently bound entries.
    tasks = {}
    for name, expected in args.graph_tasks:
        require(re.fullmatch(r'[a-zA-Z0-9][a-zA-Z0-9_-]*', name) and name != 'archive' and
                name not in tasks and re.fullmatch('[a-f0-9]{64}', expected), 'invalid graph task evidence')
        require(state(args.source/'changes'/name/'tasks.md') == expected, f'stale graph-derived tasks: {name}')
        tasks[name] = expected
    inputs['graph_tasks'] = tasks
    if args.pristine_export is not None:
        return pristine_export(args, inputs, journal['digest'])
    live = removal_plan(args, journal, items, inputs, skills, str(recovery))
    progress = journal.get('detach')
    if progress is None:
        plan = live
        reviewed = digest(packed(plan))
        progress = dict(plan=plan, digest=reviewed, completed=[])
    else:
        plan, reviewed = progress['plan'], progress['digest']
        require(digest(packed(plan)) == reviewed and plan | {'items': live['items']} == live and
                [r['path'] for r in plan['items']] == [r['path'] for r in live['items']], 'damaged or stale removal review')
        require(set(progress['completed']) <= items.keys(), 'invalid removal progress')
        for old, now in zip(plan['items'], live['items']):
            n = old['path']
            finished = (old['action'] in ('remove', 'restore') and now['action'] == 'already removed'
                        and now['observed'] == items[n]['before'])
            require(old == now or finished, f'removal review drift: {n}')
            require(n not in progress['completed'] or finished, f'completed removal drift: {n}')
    retained = [r['path'] for r in live['items'] if r['action'] == 'retain']
    recovery_argv = [sys.executable, '-B', str(recovery), 'detach', '--target', str(target),
                     '--source', str(args.source), '--registry', str(args.registry),
                     '--vibe-bin', str(args.vibe_bin)]
    for change, expected in sorted(tasks.items()):
        recovery_argv.extend(['--graph-tasks', change, expected])
    report = dict(plan=live, digest=reviewed, retained=retained, recovery=str(recovery),
                  recovery_argv=recovery_argv)
    if args.apply is None:
        return dict(report, status='pending' if 'detach' in journal else 'preview')
    require(args.apply == reviewed, 'stale removal digest')
    print(f'Loader-free recovery preview (argv): {json.dumps(recovery_argv)}', file=sys.stderr, flush=True)
    if 'detach' not in journal:
        journal['detach'] = progress
        atomic(receipt, packed(journal))
    for row in plan['items']:
        n = row['path']
        if row['action'] not in ('remove', 'restore') or n == '.vibe' or n in progress['completed']:
            continue
        dest = plain(target/n)
        actual, item = state(dest), items[n]
        if actual != item['before']:
            require(actual == row['observed'], f'drift before removal: {n}')
            if row['action'] == 'restore':
                atomic(dest, base64.b64decode(journal['changes'][n]['original']))
            elif actual == DIR:
                dest.rmdir()
            else:
                dest.unlink()
        require(state(dest) == item['before'], f'incomplete removal: {n}')
        progress['completed'].append(n)
        atomic(receipt, packed(journal))
    # Keep evidence for retained, non-preexisting items. A repeat cannot turn a
    # retained edit into a newly authorized removal. Otherwise restore a clean tree.
    incomplete = any(r['action'] == 'retain' and items[r['path']]['ownership'] != 'preserved'
                     for r in live['items'])
    if not incomplete:
        receipt.unlink()
        if items['.vibe']['ownership'] == 'created':
            (target/'.vibe').rmdir()
    return dict(report, status='incomplete' if incomplete else 'complete')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest='operation', required=True)
    for op in ('attach', 'detach'):
        cmd = commands.add_parser(op)
        for flag in ('target','source','vibe-bin','registry'):
            cmd.add_argument('--'+flag, type=Path, required=True)
        cmd.add_argument('--apply', metavar='REVIEWED_DIGEST')
        if op == 'attach':
            cmd.add_argument('--skill', action='append', default=[])
        else:
            cmd.set_defaults(skill=[])
            cmd.add_argument('--pristine-export', type=Path, metavar='DIR', help='export a copy instead of removing tooling')
            cmd.add_argument('--graph-tasks', nargs=2, action='append', default=[], metavar=('CHANGE', 'SHA256'))
    args = parser.parse_args()
    try:
        print(json.dumps((attach if args.operation == 'attach' else detach)(args), indent=2))
    except (ValueError, OSError, KeyError, TypeError) as error:
        parser.exit(1, f'{args.operation} refused: {error}\n')


if __name__ == '__main__':
    main()
