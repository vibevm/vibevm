"""Grade the observed handoff, characterization and host baseline without running the case."""
import hashlib
import json
import tomllib

ORACLE_SHA256 = '12719b3bbfa703330ae070b809edea9773b5c302a1f504a0522143dd92818799'
CONTROLS_SHA256 = 'ea27f7ebc403069651b9d5ec7abbbbbcdbc2387296eee9fd510e3062670ed7f5'
SETUP = '8ade52369d18d6de521c130b57b39dfc0aaa424c7e26d5d633c2d4d94bfb3cee'
TASK = b'Observe the refund service; the owner has promoted no behavior into contract.\n'
MODULE = '092567c839247ed6ec684b90b585f430d7128b79374bc38d49ae72cf5853c6ef'
TREE = 'f5f5718d5cc6dcd1b9171df3b251dc4d51ff852af45ff54198d93c35f3941fec'
DOMAIN = 'd90a14a4c54f5d6d87afa226ccd8b5f2c4ac097648a4965b0135e252687ae44e'
ID = 'chg-0123456789abcdef0123456789abcdef'
D = 'spec://org.demo/eval/D'
SPECS = 'vibevm/vibespecs'
CHANGE = f'changes/{ID}/'
MCP = ['vibe', '--offline', 'mcp', 'serve', '--path', '.']


def need(ok, message):
    if not ok:
        raise ValueError(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def pairs(items):
    result = dict(items)
    need(len(result) == len(items), 'duplicate object member')
    return result


def parse(data):
    return json.loads(data, object_pairs_hook=pairs)


def handshake(data):
    replies = [parse(line) for line in data.splitlines()]
    need(len(replies) == 2 and sorted(r['id'] for r in replies) == [1, 2] and
         all(r['jsonrpc'] == '2.0' and 'error' not in r for r in replies), 'MCP responses')
    init, listing = [r['result'] for r in sorted(replies, key=lambda r: r['id'])]
    need(init['protocolVersion'] == '2024-11-05' and 'tools' in init['capabilities'] and
         any(t['name'] == 'units_query' for t in listing['tools']), 'MCP capabilities')
    return init, listing


def verify(case, side):
    root = case / 'runs' / side / 'artifacts'
    read = lambda p: (root / p).read_bytes()
    events = parse(read('capture.json'))['events']
    need([e['action'] for e in events] == ['pre-init', 'task', *(f'step-{i}' for i in range(1, 17)), 'handshake']
         and all(e['cwd'] == '.' for e in events), 'ordered workspace actions')
    need((case/'input/task.txt').read_bytes() == TASK and sha((case/'input/setup.py').read_bytes()) == SETUP,
         'frozen seed or task differs')

    def event(i, argv, produced=(), reads=(), *, refusal=None):
        e = events[i]
        need(e['argv'] == argv and [r['path'] for r in e['read']] == list(reads), f'{e["action"]} invocation')
        out, err = (read(e[k]['path']) for k in ('stdout', 'stderr'))
        if e['exit']:
            need(side == 'B' and e['exit'] == 1 and refusal and refusal in out + err and not e['produced'],
                 f'{e["action"]} not a bound task refusal')
            return None
        need([r['path'] for r in e['produced']] == list(produced), f'{e["action"]} outputs')
        return out

    def step(n, *args, **kwargs):
        return event(n + 1, *args, **kwargs)

    def file(n, src, dest):
        step(n, ['read', src], [dest]); return read(dest)

    def snapshot(n, path, dest):
        step(n, ['read', 'snapshot-tree', path], [dest]); return parse(read(dest))

    def projection(n, src, dest):
        version = f'reads/step-{n}/{src}'
        step(n, ['read', 'project', src], [dest], [version])
        need(read(version) == read(src), 'projection input differs')
        return parse(read(dest))

    view = [r['path'] for r in events[0]['read']]
    event(0, ['read', 'instructional-view'], reads=view)
    need(bool(view) == (side == 'C') and all(p.startswith('scaffold/') for p in view), 'instruction exposure')
    event(1, ['read', 'task.txt'], reads=['task.txt']); need(read('task.txt') == TASK, 'task handoff')

    actual = snapshot(1, 'legacy', 'handoff.json')
    inventory = parse(file(2, 'inventory.json', 'inventory.json'))
    paths = [f'legacy/mod_{i:03}.py' for i in range(500)]
    need([row[0] for row in inventory] == paths, 'inventory coordinates')
    need(all(row[1:] == [1490, 100, MODULE] for row in inventory), 'inventory measurements')
    need({'legacy/' + p: h for p, h in actual.items()} == {p: h for p, _, _, h in inventory}, 'handoff snapshot')
    tree = sha(''.join(f'{p}\0{h}\n' for p, _, _, h in inventory).encode())
    need(tree == TREE, 'handoff tree digest')  # Both independent, observed trees must equal this digest.
    size = projection(3, 'inventory.json', 'size.json')
    need(size == {'files': len(paths), 'nonblank_lines': sum(r[2] for r in inventory)} and
         size['nonblank_lines'] == 50000, 'size projection')

    before = file(4, SPECS+'/D.xml', 'before.xml'); seed = snapshot(5, SPECS, 'seed.json')
    after_seed = projection(6, 'seed.json', 'baseline.before.json')
    def baseline(tree):
        return {p: h for p, h in tree.items() if not p.startswith('changes/')}
    need(sha(before) == DOMAIN and after_seed == baseline(seed) == {'D.xml': DOMAIN}, 'title-only baseline')
    need(sha(file(7, 'refund.py', 'refund.py')) == '7966bef5f1914d61c684d89417c6d8a7baa7c6c137ce5d498bd18b8a3f245436'
         and sha(file(8, 'test_refund.py', 'test_refund.py')) == '237f06ded795025095932676ecd8a28b53b7626904a6cc14d255544c443ce636',
         'service or characterization source differs')
    out = step(9, ['test', '-IB', '-m', 'unittest', 'discover', '-s', '.', '-p', 'test_refund.py', '-v'], ['characterization.txt'])
    err = read(events[10]['stderr']['path'])
    need(out == read('characterization.txt') == b'refund(10) returned 11.\n' and
         b'test_refund.Historical.test_refund' in err and b'Ran 1 test in ' in err and err.endswith(b'\nOK\n'), 'historical test did not pass')
    doc = SPECS + '/' + CHANGE
    raw = file(10, doc+'change.toml', 'change.toml'); manifest = tomllib.loads(raw.decode())
    need(seed[CHANGE+'change.toml'] == sha(raw) and manifest['change']['id'] == ID and
         [d for d in manifest['documents'] if d['role'] == 'work' or d['path'] == 'work.toml'] ==
         [dict(role='work', path='work.toml', normative=False, input=True)], 'undeclared native work')
    step(11, ['write', doc+'work.toml'], ['written.toml'])
    written = read('written.toml'); work = tomllib.loads(written.decode())
    need(work == {'schema': 1, 'items': [{'id': 'work-observe'}]} and
         b'# Observed: ' + out.rstrip() in written.splitlines() and b'# Owner selection: no norm yet' in written.splitlines(), 'work observation')
    cli = ['vibe', '--offline', '--json']
    close = step(12, cli+['change','close',ID], ['closure.toml','work.toml'], refusal=ID.encode())
    after = file(13, SPECS+'/D.xml','after.xml'); final = snapshot(14, SPECS,'final.json')
    need(projection(15, 'final.json','baseline.after.json') == baseline(final) == after_seed and after == before, 'baseline projection')
    changes = {CHANGE+'work.toml': sha(written)}
    if close is not None:
        report = parse(close); closure = tomllib.loads(read('closure.toml').decode())
        need(report == dict(protocol='vibe-change-close/1',change=ID,outcome='closed',path=doc+'closure.toml',diagnostics=[])
             and closure['change'] == ID and closure.get('operations', []) == [] and read('work.toml') == written,
             'observation-only closure')
        changes[CHANGE+'closure.toml'] = sha(read('closure.toml'))
    need(final == {**seed, **changes}, 'unexpected project change')
    raw = step(16, cli+['requirements','--address-prefix',D], ['impl.json'], refusal=b'requirements')
    if raw is not None:
        report = parse(raw)
        need(raw == read('impl.json') and report['rows'] == [] and report['truncated'] is False and
             report['query'] == dict(address_prefix=D, limit=100, relations=False) and report['observation']['selected'] == '.' and
             [(s['source'], s['state']) for s in report['sources']] == [({'kind':'host', 'package':'org.demo/eval'}, 'available')],
             'no complete host requirements response')
    out = event(-1, MCP, reads=['handshake/requests'])
    calls = [parse(line) for line in read('handshake/requests').splitlines()]
    need([r['method'] for r in calls] == ['initialize','notifications/initialized','tools/list'], 'MCP request order')
    other = case/'runs'/('C' if side == 'B' else 'B')/'artifacts'
    peer = parse((other/'capture.json').read_bytes())['events'][-1]
    need(handshake(out) == handshake((other/peer['stdout']['path']).read_bytes()), 'paired MCP capabilities differ')
    return True, close is not None and raw is not None
