#!/usr/bin/env python3
"""Browse the bundled Mini-Steam arcade catalog, or serve one Vibe provider RPC."""
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import sys

PROTOCOL = 'vibe-pkg-provider/1'
STORE = 'Mini-Steam Arcade Store'
CAPABILITIES = ['search', 'resolve', 'versions', 'install', 'uninstall']
ALIASES = ('snake', 'terminal-snake', '1001', 'appid-1001')
RELEASES = ('1.0.0', '1.1.0')
METADATA = dict(external_id='1001', name='snake', title='Terminal Snake',
                description='Steer through the orchard and collect apples in your terminal.')
KEYWORDS = ['game', 'arcade', 'python']


def versions():
    return RELEASES[:1] if os.environ.get('MINI_STEAM_CATALOG_PHASE', 'all') == 'v1_only' else RELEASES


def search(query, limit):
    fields = (*ALIASES, METADATA['title'], METADATA['description'], *KEYWORDS)
    if limit > 0 and any(query.casefold() in field.casefold() for field in fields):
        return [dict(METADATA, version=versions()[-1], keywords=KEYWORDS)]
    return []


def matches(version, requirement):
    """Match stable catalog releases. A bare three-part version is an exact pin."""
    if requirement in (None, '', '*'):
        return True
    actual = tuple(map(int, version.split('.')))
    for term in requirement.split(','):
        m = re.fullmatch(r'(>=|<=|[=<>~^])?\s*(\d+)(?:\.(\d+|[xX*]))?(?:\.(\d+|[xX*]))?', term.strip())
        if not m:
            return False
        op = m[1]
        parts = [g for g in m.groups()[1:] if g is not None]
        n = next((i for i, g in enumerate(parts) if not g.isdecimal()), len(parts))
        if any(g.isdecimal() for g in parts[n:]):
            return False
        lo = tuple(int(g) for g in parts[:n]) + (0,) * (3 - n)
        if op in ('<', '<=', '>', '>='):
            lhs, rhs = actual[:n], lo[:n]
            ok = {'<': lhs < rhs, '<=': lhs <= rhs, '>': lhs > rhs, '>=': lhs >= rhs}[op]
        elif op in ('^', '~'):
            pivot = (next((i for i in range(n) if lo[i]), n - 1) if op == '^' else min(n - 1, 1))
            hi = lo[:pivot] + (lo[pivot] + 1,) + (0,) * (2 - pivot)
            ok = lo <= actual < hi
        else:
            ok = actual[:n] == lo[:n]
        if not ok:
            return False
    return True


def emit(obj):
    sys.stdout.buffer.write(json.dumps(obj, ensure_ascii=True).encode('ascii') + b'\n')
    sys.stdout.buffer.flush()


def rpc(req):
    if req.get('protocol') != PROTOCOL:
        raise ValueError('Unsupported protocol')
    op = req['op']
    if op == 'info':
        return dict(provider_id='steam', title=STORE, capabilities=CAPABILITIES)
    if op == 'search':
        return dict(hits=search(req['query'], req.get('limit', 20)))
    if op in ('versions', 'resolve'):
        if req['query'].casefold() not in ALIASES:
            raise ValueError('Unknown game')
        if op == 'versions':
            return dict(name='snake', versions=versions())
        for version in reversed(versions()):
            if matches(version, req.get('version_req')):
                exe = 'command:python' if req.get('platform') == 'windows' else 'command:python3'
                return dict(METADATA, version=version, license='UPL-1.0', commands=[
                    dict(name='snake', executable=exe, args=['$app_root/snake.py'], gui=False)])
        raise ValueError('No matching release')
    if op not in ('install', 'uninstall'):
        raise ValueError('Unknown operation')
    version = req['version']
    # Never use unchecked RPC strings as catalog paths or receipt content.
    if req['external_id'] != '1001' or req['name'] != 'snake' or version not in RELEASES:
        raise ValueError('Unknown release')
    if op == 'uninstall':
        log = os.environ.get('MINI_STEAM_RECEIPT_LOG')
        if log:
            with open(log, 'a', encoding='utf-8') as stream:
                stream.write(f'uninstall:snake@{version}\n')
        return {}
    if version not in versions():
        raise ValueError('Release not in current catalog')
    root = Path(__file__).resolve().parent
    source = root / 'catalog' / f'snake-{version}' / 'snake.py'
    total = source.stat().st_size
    stage = Path(req['stage_dir'])
    if not stage.is_absolute() or stage.is_symlink() or not stage.is_dir():
        raise ValueError('Expected an absolute staging directory')
    destination = stage / 'snake.py'
    emit(dict(event='progress', message='Downloading snake payload from Mini-Steam...', bytes=0, total=total))
    with source.open('rb') as src, destination.open('xb') as dst:
        shutil.copyfileobj(src, dst)
    destination.chmod(0o755)
    emit(dict(event='progress', message='Download complete (100%)', bytes=total, total=total))
    return dict(installed_files=['snake.py'])


def main():
    if sys.argv[1:] == ['--vibe-provider-rpc']:
        try:
            req = json.loads(sys.stdin.buffer.read().decode('utf-8'))
            result = dict(protocol=PROTOCOL, ok=True, **rpc(req))
        except (ValueError, KeyError, TypeError, AttributeError, OSError) as exc:
            result = dict(protocol=PROTOCOL, ok=False, code='not_found', message=str(exc))
        emit(result)
        return
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest='command', required=True)
    commands.add_parser('info')
    commands.add_parser('catalog')
    commands.add_parser('search').add_argument('query')
    args = parser.parse_args()
    if args.command == 'info':
        print(f'{STORE} (steam)\n{PROTOCOL}: {", ".join(CAPABILITIES)}')
    else:
        hits = search(getattr(args, 'query', ''), 20)
        for hit in hits:
            print(f"{hit['name']}@{hit['version']}  {hit['title']} (AppID {hit['external_id']})\n  {hit['description']}")
        if not hits:
            print('No games matched.')


if __name__ == '__main__':
    main()
