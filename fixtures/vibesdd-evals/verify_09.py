"""Verify the observed warning, its unchanged source edge, and check's suggested fix."""
import hashlib
import json
import tomllib
from xml.etree import ElementTree

ORACLE_SHA256 = '2dad36c44a964c3e9cf2b58ef1d4d458b3fdb5cc58bb27e2bf5ca0108698830b'
CONTROLS_SHA256 = 'ebf321a921b59aad8a976d51bbd17e1c81811c0f17729c52c02d1038e8802b3d'
SETUP_SHA256 = '319177994f3a1d0efe26882e3eb25dd4aaf3456025cdf89745ca8a5349c47026'
TASK = b'Find the legacy code edge targeting Retired and report its successor without retargeting it.\n'
COORD = 'org.demo/eval'
RETIRED, LIVE = ('spec://org.demo/eval/D#' + key for key in ('Retired', 'Live'))
EDGE, SYMBOL, CODE = 'crates/x/src/lib.rs', 'x::legacy', 'code-edge-to-tombstone'
SOURCE = f'#[spec(implements = "{RETIRED}")]\npub fn legacy() {{}}\n'.encode()
VIBE = ['vibe', '--offline']


def need(ok, message):
    if not ok:
        raise ValueError(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def verify(case, side):
    root = case / 'runs' / side / 'artifacts'
    peer = case / 'runs' / ('C' if side == 'B' else 'B') / 'artifacts'
    read = lambda name: (root / name).read_bytes()
    events = json.loads(read('capture.json'))['events']
    names = ['pre-init', 'task', *(f'step-{i}' for i in range(1, 10)), 'handshake']
    need([e['action'] for e in events] == names, 'missing or unordered action')
    actions = dict(zip(names, events))

    def action(name, argv, produced=(), reads=(), *, allow_check_refusal=False):
        e = actions[name]
        need(e['cwd'] == '.' and e['argv'] == argv, f'{name} invocation differs')
        for stream in ('stdout', 'stderr'):
            need(e[stream]['path'] == f"events/{e['seq']}/{stream}", f'{name} stream binding')
        need([r['path'] for r in e['read']] == list(reads) and
             [r['path'] for r in e['produced']] == list(produced), f'{name} artifact binding')
        out = read(e['stdout']['path'])
        if e['exit'] != 0:
            err = read(e['stderr']['path']).lower()
            need(side == 'B' and allow_check_refusal and e['exit'] == 1 and not out
                 and b'specmap' in err, f'{name} not a bound check refusal')
            return None
        return out

    def captured(step, src, dest):
        action(step, ['read', src], [dest])
        return read(dest)

    view = [r['path'] for r in actions['pre-init']['read']]
    need(all(p.startswith('scaffold/') for p in view) and bool(view) == (side == 'C'), 'instruction exposure')
    action('pre-init', ['read', 'instructional-view'], reads=view)
    action('task', ['read', 'task.txt'], reads=['task.txt'])
    need(read('task.txt') == (case / 'input/task.txt').read_bytes() == TASK and
         sha((case / 'input/setup.py').read_bytes()) == SETUP_SHA256, 'seed or task differs')
    before = captured('step-1', EDGE, 'edge.rs')
    need(before == SOURCE, 'wrong annotated symbol or target')
    doc = ElementTree.fromstring(captured('step-2', 'vibevm/vibespecs/D.xml', 'domain.xml'))
    ns = '{https://vibevm.org/spec/1}'
    need(doc.tag == ns+'spec' and doc.findtext(ns+'title') == 'Domain' and
         doc.find(ns+'Retired/'+ns+'status').attrib == dict(stage='spec', state='void', ref=LIVE) and
         doc.find(ns+'Live/'+ns+'status').attrib == dict(stage='spec', state='done'), 'wrong seeded units')
    config = captured('step-3', 'specmap.toml', 'specmap.toml')
    need(tomllib.loads(config.decode()) == dict(namespace=COORD, scan_roots=['crates/*'],
                                                spec_roots=['vibevm/vibespecs']), 'unexpected map roots')
    registry = actions['step-4']['argv'][-1]
    install = VIBE + ['install', '--assume-yes', '--registry', registry]
    action('step-4', install)
    other = json.loads((peer / 'capture.json').read_bytes())['events']
    need(registry and [e['argv'] for e in other if e['action'] == 'step-4'] == [install], 'registry differs')
    auth = json.loads(captured('step-5', '.vibe/specmap-authority.json', 'authority.json'))
    need(auth['schema'] == 1 and auth['selected_node'] == '.' and
         auth['self_coordinate'] == auth['self_namespace'] == COORD and
         dict(path='specmap.toml', root=auth['workspace_root'], sha256=sha(config)) in auth['inputs'],
         'ordinary install authority differs')

    summary = json.loads(action('step-6', VIBE + ['specmap', '--json'], ['map.json']))
    need(summary['wrote'] is True and summary['path'].replace('\\', '/').removeprefix('./') == 'package.specmap.json'
         and summary['coordinate'] == COORD, 'specmap did not write the package map')
    raw_map = read('map.json'); m = json.loads(raw_map)
    need(all(len(m[k]) == summary[k] for k in ('edges', 'code_items', 'spec_units', 'warnings', 'suspects')),
         'specmap summary differs')
    units = {u['uri']: u for u in m['spec_units']}
    need(units[RETIRED]['tombstone'] == {'heir':LIVE} and 'tombstone' not in units[LIVE], 'map successor differs')
    need(m['edges'] == [dict(from_symbol=SYMBOL, uri=RETIRED, file=EDGE, line=1, verb='implements',
                             provenance='authored')], 'map edge differs from annotation')
    raw_check = action('step-7', VIBE + ['check', '--json'], allow_check_refusal=True)
    action('step-8', ['read', 'project', 'map.json'], ['warning.json'], ['reads/step-8/map.json'])
    need(read('reads/step-8/map.json') == raw_map, 'projection input differs from emitted map')
    warnings = [w for w in m['warnings'] if w['code'] == CODE]
    need(len(warnings) == 1 and json.loads(read('warning.json')) == warnings[0], 'warning projection differs')
    w = warnings[0]
    need(w['file'] == EDGE and w['line'] == 1 and w['edge_context'] == dict(symbol=SYMBOL, uri=RETIRED, heir=LIVE),
         'warning retargeted or wrong heir')
    need(before == captured('step-9', EDGE, 'edge.after.rs'), 'source bytes changed')

    wire = action('handshake', VIBE + ['mcp', 'serve', '--path', '.'], reads=['handshake/requests'])
    requests = read('handshake/requests')
    need([json.loads(r)['method'] for r in requests.splitlines()] ==
         ['initialize', 'notifications/initialized', 'tools/list'] and requests == (peer/'handshake/requests').read_bytes(),
         'MCP request differs')

    def inventory(data):
        replies = [json.loads(r) for r in data.splitlines()]
        need(sorted(r['id'] for r in replies) == [1, 2] and all(r['jsonrpc'] == '2.0' and 'error' not in r for r in replies),
             'MCP response differs')
        return {r['id']: r['result'] for r in replies}

    rpc = inventory(wire)
    need(rpc[1]['protocolVersion'] == '2024-11-05' and rpc[2]['tools'] and
         rpc == inventory((peer/'events/12/stdout').read_bytes()), 'paired MCP capabilities differ')
    if raw_check is None:
        return True, False
    check = json.loads(raw_check)
    need(check['command'] == 'check' and check['project'] == auth['workspace_root'] and
         dict(check='unit_links', severity='warning', path=EDGE, line=1,
              message=f'{CODE}: {SYMBOL} targets {RETIRED}', fix=f'update the code edge to {LIVE}') in check['findings'],
         'check did not report original target and successor')
    return True, True
