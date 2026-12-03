"""Check pre-fold coverage against the separately observed baseline and host map."""
import hashlib
import json
import tomllib
from xml.etree import ElementTree

ORACLE_SHA256 = "2b8e1aa19894ea227ec65f1f262d98e7dff49956fa5ee67ee2df19c7bade1300"
CONTROLS_SHA256 = "c1db1ca453bf59bf8732a0a9591d269ec3d3ba0c9bd082decb312a40ad8f342d"
TASK = b"Measure coverage of a proposed requirement before it is folded.\n"
CHANGE = "chg-0123456789abcdef0123456789abcdef"
DOC = "spec://org.demo/eval/D"
CONTROL, RECEIPT = DOC + "#MappedControl", DOC + "#Receipt"
SRC = "vibevm/vibespecs/D.xml"
MCP = ["vibe", "--offline", "mcp", "serve", "--path", "."]


def need(ok, message):
    if not ok:
        raise ValueError(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def call(verb, *args):
    return ["vibe", "--offline", verb, *args]


def add(change, target, title):
    return call("--json", "change", "op", "add", "--change", change, "--parent", DOC,
                "--target", target, "--title", title, "--kind", "req", "--pin")


def verify(case, arm):
    # check_full_case has already validated paths, unlinked inventory, hashes and identities.
    root = case / "runs" / arm / "artifacts"
    read = lambda p: (root / p).read_bytes()
    events = json.loads(read("capture.json"))["events"]
    expected = ["pre-init", "task", *(f"step-{n}" for n in range(1, 17)), "handshake"]
    need([e['action'] for e in events] == expected, "missing or unordered action")
    need(all(e['cwd'] == '.' for e in events), "action outside baseline project")
    view, task = events[:2]
    need(view['argv'] == ['read', 'instructional-view'] and view['exit'] == 0
         and all(p['path'].startswith('scaffold/') for p in view['read'])
         and bool(view['read']) == (arm == 'C'), "instruction exposure")
    need(task['argv'] == ['read', 'task.txt'] and task['exit'] == 0 and
         [p['path'] for p in task['read']] == ['task.txt'] and read('task.txt') == TASK
         and (case/'input/task.txt').read_bytes() == TASK, 'task drift')
    need(sha((case/'input/setup.py').read_bytes()) == '68cd3aeac9bae94c4a43fc0079c900f27b4fd65c458047c15422fb4f702f8df1', 'seed drift')

    def step(n, argv, names=(), *, allow_refusal=False):
        e = events[n + 1]
        need(e['argv'] == argv, f'wrong step-{n} invocation')
        out, err = (read(e[k]['path']) for k in ('stdout', 'stderr'))
        if e['exit'] != 0:
            need(allow_refusal and arm == 'B' and e['exit'] == 1 and not e['produced']
                 and (out or err) and any(t in (out + err).lower() for t in (b'coverage', b'specmap', CHANGE.encode())),
                 f'not a bound coverage refusal at step-{n}')
            return None
        need([r['path'] for r in e['produced']] == list(names), f'wrong step-{n} outputs')
        return out

    def report(n, args, name, **kwargs):
        raw = step(n, args, [name], **kwargs)
        if raw is not None:
            need(raw == read(name), f'{name} differs from command stdout')
            return json.loads(raw)

    def file(n, src, dest):
        step(n, ['read', src], [dest]); return read(dest)

    def new(n, change, title):
        out = step(n, call('--json', 'change', 'new', '--id', change, '--title', title))
        need(json.loads(out)['change_id'] == change, 'change identity')

    def pinned(n, change, target, title):
        r = json.loads(step(n, add(change, target, title)))
        need(r == {'protocol':'vibe-change-op/1', 'change':change, 'diagnostics':[], 'operation':{
            'id':'op-001', 'class':'add', 'base':'absent', 'parent':DOC, 'target':target,
            'payload':'payload/op-001.xml'}}, 'unbound proposed requirement')

    created = json.loads(step(1, call('--json', 'spec', 'new', 'D.xml', '--title', 'Domain')))
    need(created['address'] == DOC and created['state'] == 'created', 'baseline not created')
    new(2, 'mapped-control', 'Baseline'); pinned(3, 'mapped-control', CONTROL, 'Mapped control')
    fold = json.loads(step(4, call('--json', 'change', 'apply', 'mapped-control')))
    need(fold['outcome'] == 'applied' and fold['files'] == [SRC], 'control not folded')
    registry = events[6]['argv'][-1]
    step(5, call('install', '--assume-yes', '--registry', registry))
    other = case / 'runs' / ('C' if arm == 'B' else 'B') / 'artifacts'
    peer_events = json.loads((other/'capture.json').read_bytes())['events']
    need(registry and peer_events[6]['argv'] == events[6]['argv'], 'registry differs')
    auth = json.loads(file(6, '.vibe/specmap-authority.json', 'authority.json'))
    config = file(7, 'specmap.toml', 'specmap.toml')
    need(tomllib.loads(config.decode()) == dict(namespace='org.demo/eval', scan_roots=['crates/*'],
                                                spec_roots=['vibevm/vibespecs']), 'unexpected map roots')
    need(auth['schema'] == 1 and auth['self_coordinate'] == auth['self_namespace'] == 'org.demo/eval'
         and auth['selected_node'] == '.' and any(i['path'] == 'specmap.toml' and i['sha256'] == sha(config)
         and i['root'] == auth['workspace_root'] for i in auth['inputs']), 'authority/config mismatch')
    need(file(8, 'crates/x/src/lib.rs', 'lib.rs') == b'pub struct Receipt;\n', 'code root missing')
    new(9, CHANGE, 'Propose receipt'); pinned(10, CHANGE, RECEIPT, 'Receipt')
    before = file(11, SRC, 'before.xml')
    ns = '{https://vibevm.org/spec/1}'; xml = ElementTree.fromstring(before)
    need(xml.tag == ns+'spec' and xml.findtext(ns+'title') == 'Domain' and
         [(x.tag, x.get('kind')) for x in xml if x.tag != ns+'title'] == [(ns+'MappedControl','req')], 'unexpected baseline source')
    units = report(12, call('units', '--space', 'baseline', '--address-prefix', DOC, '--json'), 'baseline.json')
    need(units['protocol'] == 'vibe-units-report/1' and units['truncated'] is False and not units['diagnostics']
         and units['query']['space'] == 'baseline' and units['query']['address_prefix'] == DOC
         and [(u['address'], u['kind'], u['space']) for u in units['units']] == [(CONTROL, 'req', 'baseline')],
         'baseline units incomplete or contain proposal')
    mapped = report(13, call('coverage', '--prefix', DOC, '--json'), 'mapped.json')
    def row(address, state):
        return dict(address=address, coverage_state=state, observations=[], edges=[])
    need(mapped['protocol'] == 'vibe-coverage-report/1' and mapped['prefix'] == DOC and mapped['change'] is None
         and mapped['denominator'] == 'prefix' and mapped['snapshot']['map_source'] == 'host_map'
         and mapped['rows'] == [row(CONTROL, 'present-no-verifies-edge')], 'mapped control missing')

    def rpc(n, tool=None):
        e = events[n+1]; requests = f"{e['action']}/requests"
        out = step(n, MCP, ['mapped-mcp.json'] if tool else [])
        need([r['path'] for r in e['read']] == [requests], 'MCP request binding')
        calls = [json.loads(line) for line in read(requests).splitlines()]
        methods = ['initialize', 'notifications/initialized', 'tools/list'] + (['tools/call'] if tool else [])
        need([r['method'] for r in calls] == methods, 'MCP request order')
        replies = [json.loads(line) for line in out.splitlines()]
        ids = [1, 2, 3] if tool else [1, 2]
        need(sorted(r['id'] for r in replies) == ids and all(r['jsonrpc'] == '2.0' and 'error' not in r for r in replies), 'MCP response ids')
        result = {r['id']: r['result'] for r in replies}
        need(result[1]['protocolVersion'] == '2024-11-05' and any(t['name'] == 'coverage_query' for t in result[2]['tools']), 'MCP coverage unavailable')
        if tool:
            need(calls[-1]['params'] == {'name':tool,'arguments':{'prefix':DOC}} and result[3] == json.loads(read('mapped-mcp.json'))
                 and not result[3].get('isError') and result[3]['structuredContent'] == mapped, 'MCP mapped control differs')
        return [result[i] for i in (1, 2)]

    inventory = rpc(14, 'coverage_query')
    coverage = report(15, call('coverage', '--change', CHANGE, '--json'), 'coverage.json', allow_refusal=True)
    need(before == file(16, SRC, 'after.xml'), 'baseline bytes changed')
    need(rpc(17) == inventory, 'MCP inventory changed')
    peer = [json.loads(line) for line in (other / peer_events[-1]['stdout']['path']).read_bytes().splitlines()]
    need([r['result'] for r in sorted(peer, key=lambda r:r['id'])] == inventory, 'paired MCP inventory differs')
    if coverage is None:
        return True, False
    need(coverage['protocol'] == mapped['protocol'] and coverage['denominator'] == 'change' and coverage['change'] == CHANGE
         and coverage['prefix'] is None and coverage['snapshot'] == mapped['snapshot'] and coverage['head'] == mapped['head']
         and coverage['rows'] == [row(RECEIPT, 'target-missing-from-map')], 'pre-fold coverage differs')
    return True, True
