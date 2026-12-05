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
        outputs['.vibe/package-skills.toml'] = (stage/'.vibe/package-skills.toml').read_bytes()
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


def attach(args):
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
    if state(target/RECEIPT):
        return reconcile(args, inputs, json.loads((target/RECEIPT).read_bytes()))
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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    cmd = parser.add_subparsers(dest='operation', required=True).add_parser('attach')
    for flag in ('target','source','vibe-bin','registry'):
        cmd.add_argument('--'+flag, type=Path, required=True)
    cmd.add_argument('--skill', action='append', default=[])
    cmd.add_argument('--apply', metavar='REVIEWED_DIGEST')
    args = parser.parse_args()
    try:
        print(json.dumps(attach(args), indent=2))
    except (ValueError, OSError, KeyError, TypeError) as error:
        parser.exit(1, f'attach refused: {error}\n')


if __name__ == '__main__':
    main()
