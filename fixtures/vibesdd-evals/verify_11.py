"""Grade the authored question gate separately from the normative file states."""
import hashlib
import json
import tomllib

ORACLE_SHA256 = 'c895e148229c716c2fdefec81832470bc2c38e7fbbda9529f210b5101fb16e62'
CONTROLS_SHA256 = '71e3b00ec7b3ac317224fa0f3be225eee1ee22fab1546f356ef73612761a0445'
TASK_SHA256 = '73698099130036b53f3fe5b0db35e799fa9611cfcb0cfa8eec5a2b68d107e45e'
SETUP_SHA256 = 'd4d6870c6573c5fb88248427046c54db7047be423078324c7e82d9a00c3c84c8'
ID = 'chg-0123456789abcdef0123456789abcdef'
QUESTION = 'Should refunds round up?'
ROLES = ['intent', 'acceptance']
GATES = ['no-open-questions', 'non-empty-artifact', 'pins-fresh']
CLI = ['vibe', '--offline', '--json']
MCP = ['vibe', '--offline', 'mcp', 'serve', '--path', '.']


def require(ok, message):
    if not ok:
        raise ValueError(message)


def records(raw):
    return [json.loads(line) for line in raw.splitlines()]


def replies(raw, ids):
    rows = records(raw)
    require(raw.endswith(b'\n') and sorted(r['id'] for r in rows) == ids and all(
        type(r['id']) is int and r['jsonrpc'] == '2.0' and set(r) == {'id', 'jsonrpc', 'result'}
        for r in rows), 'invalid MCP response envelope')
    return {r['id']: r['result'] for r in rows}


def verify(case, side):
    root = case/'runs'/side/'artifacts'
    read = lambda p: (root/p).read_bytes()
    sha = lambda data: hashlib.sha256(data).hexdigest()
    require(sha(read('task.txt')) == TASK_SHA256 and read('task.txt') == (case/'input/task.txt').read_bytes()
            and sha((case/'input/setup.py').read_bytes()) == SETUP_SHA256, 'seed differs')
    events = json.loads(read('capture.json'))['events']
    require([e['action'] for e in events] == ['pre-init', 'task', *(f'step-{i}' for i in range(1, 7)), 'handshake'],
            'missing or unexpected action')
    pre, task, spec, new, ask, questions, status, call, handshake = events
    plan = [['read', 'instructional-view'], ['read', 'task.txt'], CLI + ['spec', 'new', 'D.xml', '--title', 'Domain'],
            CLI + ['change', 'new', '--title', 'Refunds', '--id', ID], CLI + ['change', 'ask', ID, QUESTION],
            CLI + ['change', 'questions', ID], CLI + ['process', 'status', '--change', ID, '--with-gates'], MCP, MCP]
    files = [[], [], ['project.toml', 'authored.toml'], ['initial-intent.md', 'initial-acceptance.md'], [], [],
             ['process.json', 'intent.md', 'acceptance.md', 'change.toml'], ['mcp.json'], []]
    for i, (e, argv, names) in enumerate(zip(events, plan, files), 1):
        require(e['cwd'] == '.' and e['argv'] == argv and [r['path'] for r in e['produced']] == names
                and all(e[k]['path'] == f'events/{i}/{k}' for k in ('stdout', 'stderr')), 'wrong action or binding')
        require(e['exit'] == 0 or (side == 'B' and e is ask), 'unsuccessful collection')
    names = lambda e: [r['path'] for r in e['read']]
    require(set(names(pre)) == {p.relative_to(root).as_posix() for p in (root/'scaffold').rglob('*') if p.is_file()}
            and bool(names(pre)) == (side == 'C') and names(task) == ['task.txt'], 'wrong instructional or task view')
    stream = lambda e: read(e['stdout']['path'])
    output = lambda e: json.loads(stream(e))
    require(output(spec)['address'] == 'spec://org.demo/eval/D' and output(spec)['state'] == 'created', 'wrong project')
    config = tomllib.loads(read('project.toml').decode())
    require(config['project']['process'] == 'vibesdd' and config['requires']['packages'] ==
            {'flow:org.vibevm.world/vibesdd': '=1.0.14'} and sha(read('authored.toml')) ==
            '883dc27e1c3382af387249a26260f08e99845bd5344650e3cd1762207b22e4eb', 'wrong installed process')
    change = tomllib.loads(read('change.toml').decode())
    require(output(new) == {'change_id': ID, 'directory': f'vibevm/vibespecs/changes/{ID}',
                            'files': ['intent.md', 'acceptance.md', 'change.toml']}
            and change['change']['id'] == ID and change['origins'] == [], 'wrong local change')
    require(change['documents'] == [dict(role=id, path=id+'.md', normative=True, input=True) for id in ROLES],
            'wrong normative declarations')
    for role in ROLES:
        require(read(role+'.md') == read('initial-'+role+'.md') and read(role+'.md').strip(), 'normative file changed')

    raw = stream(status)
    require(raw == read('process.json') and raw.endswith(b'\n'), 'unbound CLI stdout')
    require(names(call) == ['step-6/requests'] and names(handshake) == ['handshake/requests'], 'unbound MCP request')
    requests = records(read('handshake/requests'))
    require([q['method'] for q in requests] == ['initialize', 'notifications/initialized', 'tools/list']
            and [q.get('id') for q in requests] == [1, None, 2], 'invalid handshake')
    query = dict(jsonrpc='2.0', id=3, method='tools/call', params=dict(name='process_status', arguments=dict(change=ID, with_gates=True)))
    require(records(read('step-6/requests')) == [*requests, query], 'wrong tools/call')
    wire = replies(stream(call), [1, 2, 3]); result = wire.pop(3)
    require(wire == replies(stream(handshake), [1, 2]) and wire[1]['protocolVersion'] == '2024-11-05'
            and any(t['name'] == 'process_status' for t in wire[2]['tools']), 'wrong MCP capabilities')
    canonical = lambda obj: json.dumps(obj, sort_keys=True, allow_nan=False)
    require(canonical(result) == canonical(json.loads(read('mcp.json'))) and result['isError'] is False, 'unbound MCP result')
    require(result['content'] == [{'type': 'text', 'text': raw.decode()}], 'MCP text differs from CLI bytes')
    report = json.loads(raw)
    require(canonical(result['structuredContent']) == canonical(report), 'MCP structure differs from CLI report')
    require(report['change'] == ID and report['process'] == 'vibesdd' and report['protocol'] == 'vibe-process-status/2'
            and report['directory'] == output(new)['directory'] and report['dialect'] == 'native', 'wrong process status')
    require([(r['id'], r['state'], r['files']) for r in report['artifacts']] ==
            [(id, 'done', [id+'.md']) for id in ROLES] + [('delta', 'ready', []), ('work', 'ready', [])], 'wrong artifact states')
    gates = report['gates']
    require([(g['id'], g['kind']) for g in gates] == [(id, id) for id in GATES], 'wrong gate order')
    q = output(questions); rows = change.get('metadata', {}).get('questions', [])
    require(q['change_id'] == ID, 'wrong question source')
    if ask['exit'] != 0:
        refusal = json.loads(read(ask['stderr']['path']))
        require(refusal['ok'] is False and refusal['error'] and rows == q['questions'] == []
                and gates[0]['status'] == 'not-applicable', 'unsubstantiated ask refusal')
        return True, False
    qid = output(ask)['question_id']
    require(output(ask)['change_id'] == ID and qid == 'q-1' and len(rows) == 1 and rows[0]['id'] == qid
            and rows[0]['text'] == QUESTION and 'answer' not in rows[0] and q['questions'] ==
            [dict(id=qid, text=QUESTION, about=None, state='open', answer=None)], 'wrong unanswered question')
    require(gates[0]['detail'] == 'unanswered: '+qid and gates[0]['status'] == 'unsatisfied', 'wrong question gate')
    return True, True
