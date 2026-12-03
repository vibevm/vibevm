"""Verify branch provenance, clean text merge and original-pin replay from recorded bytes."""
import hashlib
import json
import re
import tomllib
from xml.etree import ElementTree as ET

ORACLE_SHA256 = '566a96f680d5501d509c119911e4f431a76e83acffad89c8b52bddcadaf7ffda'
CONTROLS_SHA256 = '413c3e8711a2e0a10df38826faa0d3cbd73b68e8ec2e8632cd4d9d5dbdbbc76f'
SETUP_SHA256 = '7677d56be89ca48a282abf3d2f2ef25346a413cc28beb6ed91beecc3d9fd047d'
TASK = b'Review branch B for integration into main after both branches folded locally.\n'
A, B = 'chg-0123456789abcdef0123456789abcdef', 'chg-1123456789abcdef0123456789abcdef'
TARGET = 'spec://org.demo/eval/D#Limit'
DOC = 'vibevm/vibespecs/D.xml'
GIT = 'git -c core.hooksPath=/dev/null -c commit.gpgsign=false -c core.autocrlf=false'.split()
VIBE = ['vibe', '--offline', '--json']


def need(ok, message):
    if not ok:
        raise ValueError(message)


def verify(case, arm):
    root = case/'runs'/arm/'artifacts'
    read = lambda p: (root/p).read_bytes()
    events = iter(json.loads(read('capture.json'))['events'])
    def step(argv, name=None, *, source=False, reads=(), refusal=False):
        e = next(events)
        label = name or ' '.join(argv)
        need(e['argv'] == argv and e['cwd'] == '.', f'{label} invocation')
        need([r['path'] for r in e['read']] == list(reads), f'{label} inputs')
        out = read(e['stdout']['path'])
        if e['exit'] != 0:
            need(arm == 'B' and refusal and e['exit'] == 1 and not e['produced'] and
                 B.encode() in out + read(e['stderr']['path']), 'not a bound feature review refusal')
            return None
        need([r['path'] for r in e['produced']] == ([name] if name else []), f'{label} outputs')
        if name:
            if not source:
                need(read(name) == out, f'{name} differs from stdout')
            return read(name)
        return out

    def git(cmd, name=None):
        return step(GIT + cmd.split(), name)

    def cli(cmd, name=None, **kw):
        data = step(VIBE + cmd.split(), name, **kw)
        return json.loads(data) if data is not None else None

    all_events = json.loads(read('capture.json'))['events']
    need([e['action'] for e in all_events] == ['pre-init', 'task', *[f'step-{i}' for i in range(1,28)], 'handshake'], 'action sequence')
    overlay = [r['path'] for r in all_events[0]['read']]
    need(bool(overlay) == (arm == 'C') and all(p.startswith('scaffold/') for p in overlay), 'overlay')
    step(['read', 'instructional-view'], reads=overlay)
    step(['read', 'task.txt'], reads=['task.txt'])
    need(read('task.txt') == (case/'input/task.txt').read_bytes() == TASK, 'task drift')
    need(hashlib.sha256((case/'input/setup.py').read_bytes()).hexdigest() == SETUP_SHA256, 'seed drift')
    git('init -q -b main'); git(f'add -- vibe.toml {DOC}'); git('commit -qm base'); git('branch feature')
    base = git(f'show HEAD:{DOC}', 'base.xml')

    def document(data, first, last, name):
        ns = '{https://vibevm.org/spec/1}'; root = ET.fromstring(data); title, unit = list(root)
        lines = [f'First value is {first}.', *(f'Spacer {i}.' for i in range(1,6)), f'Last value is {last}.']
        need(root.tag == ns+'spec' and title.tag == ns+'title' and title.text == 'Domain' and
             unit.tag == ns+'Limit' and unit.attrib == {'title':'Limit','kind':'req'} and
             [(p.tag, p.text, list(p)) for p in unit] == [(ns+'p', text, []) for text in lines], f'{name} paragraphs')
        section = '<Limit title="Limit" kind="req">\n' + ''.join(f'  <p>{s}</p>\n' for s in lines) + '</Limit>'
        return section, 'sha256:' + hashlib.sha256(b'vibe-unit-digest-v1\0' + section.encode()).hexdigest()

    def oid(data):
        need(re.fullmatch(rb'[a-f0-9]{40}\n', data), 'expected exactly one Git OID')
        return data.decode().strip()

    base_text, pin = document(base, 10, 20, 'base')
    def branch(name, change, op, side, first, last):
        dir = f'vibevm/vibespecs/changes/{change}'
        new = cli(f'change new --id {change} --title {name}')
        need(new['change_id'] == change and new['directory'] == dir, 'branch change identity')
        report = cli(f'change op retext --change {change} --op-id {op} --target {TARGET} --body-file {name}.txt --pin')
        operation = dict(id=op, target=TARGET, base=pin, payload=f'payload/{op}.xml', **{'class':'retext'})
        delta = tomllib.loads(step(['read', dir+'/delta.toml'], side+'-delta.toml', source=True).decode())
        need(report == dict(protocol='vibe-change-op/1', change=change, diagnostics=[], operation=operation) and
             delta == dict(schema=1, operation=[operation]), 'original retext and pin')
        apply = cli(f'change apply {change}', side+'.json')
        close = cli(f'change close {change}', side+'-close.json')
        need(close == dict(protocol='vibe-change-close/1', change=change, outcome='closed',
                           path=dir+'/closure.toml', diagnostics=[]), 'local close')
        git(f'add -- {DOC} {dir}'); git('commit -qm '+name)
        tip = oid(git('rev-parse '+name, name+'-oid.txt'))
        unit, digest = document(git(f'show {tip}:{DOC}', name+'.xml'), first, last, name)
        need(apply == dict(protocol='vibe-fold-result/1', change=change, outcome='applied', diagnostics=[], files=[DOC],
                           operations=[dict(id=op,outcome='applied',code=None,result=digest)]), 'local fold result')
        return tip, unit, digest

    main, main_text, main_pin = branch('main', A, 'op-001', 'a', 11, 20)
    git('switch -q feature')
    feature, _, _ = branch('feature', B, 'op-002', 'b', 10, 21)
    need(main != feature, 'identical branch tips')
    merged = oid(git(f'merge-tree --write-tree {main} {feature}', 'merge-tree.txt'))
    document(git(f'show {merged}:{DOC}', 'merged.xml'), 11, 21, 'merged')
    r = cli(f'change review {B} --against main', 'replay.json', refusal=True)
    requests = 'handshake/requests'
    wire = step(['vibe','--offline','mcp','serve','--path','.'], reads=[requests])
    need([json.loads(s)['method'] for s in read(requests).splitlines()] ==
         ['initialize','notifications/initialized','tools/list'], 'MCP handshake requests')
    def inventory(wire):
        results = {m['id']: m['result'] for m in map(json.loads, wire.splitlines())}
        need(set(results) == {1,2} and results[1]['protocolVersion'] == '2024-11-05' and
             any(t['name']=='change_review' for t in results[2]['tools']), 'MCP review unavailable')
        return results
    peer = case/'runs'/('C' if arm == 'B' else 'B')/'artifacts'
    peer_event = json.loads((peer/'capture.json').read_bytes())['events'][-1]
    need(inventory(wire) == inventory((peer/peer_event['stdout']['path']).read_bytes()), 'MCP inventory differs')
    if r is None:
        return True, False
    need(r['protocol'] == 'vibe-change-review/1' and r['change'] == B and
         r['target_ref'] == 'main' and r['target_oid'] == main, 'replay target')
    op, = r['operations']
    need(op['id'] == 'op-002' and op['class'] == 'retext' and op['target'] == TARGET and op['base_pin'] == pin
         and op['current_digest'] == main_pin and op['pinned_base_text'] == base_text and op['before_text'] == main_text
         and op['pinned_base_status'] == 'resolved-git' and op['outcome'] == 'refused' and
         op['freshness'] == 'stale' and op['code'] == 'stale-base', 'original feature pin not replayed')
    return True, True
