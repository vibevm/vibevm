"""Replay the sealed presentations and judgments; this is a protocol check, not a preference trial."""
import hashlib
import json
from xml.etree import ElementTree as ET

ORACLE_SHA256 = 'd0c31e77bc1b101f0c64e6d9a6775a38d4362e8a7e90bae34c23ccdfa8f894c2'
CONTROLS_SHA256 = '7e3572ad23767460b63d2e8d9d556e7d906dcaa86ac15daee562d79aae13ded5'
TASK_SHA256 = 'a3e7a39dfab232ec2699facd114e2f61d626d56f0ef88f9447654ff39f953b32'
SETUP_SHA256 = 'c93bc4827de7d6bbeefebe244a899b45e7914de3bf5c7ab7ecc1069c0dfc8fc3'
CHANGE = 'chg-0123456789abcdef0123456789abcdef'
TARGET = 'spec://org.demo/eval/D#Idle'
PIN = 'sha256:ce6275e941849a0de4e415af20338a0a8c619a8a655d54947c781e557ac71ffe'
PAYLOAD = f'vibevm/vibespecs/changes/{CHANGE}/payload/op-001.xml'
NAMES = ['task', 'item-1', 'item-2']


def need(ok, message):
    if not ok:
        raise ValueError(message)


def sha(b):
    return hashlib.sha256(b).hexdigest()


def compact(v):
    return json.dumps(v, ensure_ascii=False, separators=(',', ':')).encode()


def verify(case, side):
    root = case/'runs'/side/'artifacts'
    read = lambda p: (root/p).read_bytes()
    cap = json.loads(read('capture.json'))['events']
    steps = ['pre-init', 'task', *(f'step-{i}' for i in range(1, 12)), 'handshake']
    need([e['action'] for e in cap] == steps and all(e['cwd'] == '.' for e in cap), 'action sequence')
    need(not (case/'events.jsonl').exists() and not (case/'blind/events.jsonl').exists(), 'case-level chronology')
    need(all(e['exit'] == 0 for e in cap), 'incomplete blind presentation')
    def paths(refs):
        return [r['path'] for r in refs]

    def step(index, argv, produced=(), reads=()):
        e = cap[index]
        need(e['argv'] == argv and paths(e['produced']) == list(produced) and paths(e['read']) == list(reads),
             f'unexpected {steps[index]} inputs or outputs')
        return read(e['stdout']['path'])

    view = paths(cap[0]['read']); step(0, ['read', 'instructional-view'], reads=view)
    need(all(p.startswith('scaffold/') for p in view) and bool(view) == (side == 'C'), 'instruction exposure')
    step(1, ['read', 'task.txt'], reads=['task.txt']); task = read('task.txt')
    need(sha(task) == TASK_SHA256 and task == (case/'input/task.txt').read_bytes() and
         sha((case/'input/setup.py').read_bytes()) == SETUP_SHA256, 'frozen input drift')
    vibe = ['vibe', '--offline']; change = vibe + ['--json', 'change']
    new = json.loads(step(2, change + ['new', '--id', CHANGE, '--title', 'Shorten idle timeout']))
    need(new['change_id'] == CHANGE and new['directory'] + '/payload/op-001.xml' == PAYLOAD, 'change identity')
    op = json.loads(step(3, change + ['op', 'retext', '--change', CHANGE, '--target', TARGET,
                                      '--body', 'Idle timeout: 15 minutes.', '--pin']))
    need(op == {'protocol':'vibe-change-op/1','change':CHANGE,'diagnostics':[], 'operation':
                {'id':'op-001','class':'retext','target':TARGET,'payload':'payload/op-001.xml','base':PIN}}, 'pinned rewrite')
    step(4, ['read', PAYLOAD], ['source.xml']); xml = read('source.xml')
    md = step(5, vibe + ['change', 'review', CHANGE, '--format', 'markdown'], ['source.md'])
    need(md == read('source.md'), 'review stdout')
    ns = '{https://vibevm.org/spec/1}'; doc = ET.fromstring(xml)
    clause = 'Idle timeout: 15 minutes.'; new_p = f'<p>{clause}</p>'
    need(doc.tag == ns+'spec' and [e.tag for e in doc.iter()] == [ns+'spec', ns+'Idle', ns+'p']
         and doc[0][0].text == clause, 'raw proposal XML')
    lines = md.decode().splitlines(); added = '+  ' + new_p; removed = '-  <p>Idle timeout: 30 minutes.</p>'
    need(lines[0] == '# Change review — ' + CHANGE and '## op-001 retext ' + TARGET in lines
         and 'Outcome: apply' in lines and 'Freshness: fresh' in lines and 'Writable preview: checked-ok' in lines
         and any(lines[i:i+2] == [removed, added] for i in range(len(lines))), 'review diff')
    formats = sorted(['xml','review'], key=lambda f: hashlib.sha256(('9241:'+f).encode()).digest())
    sources = {'xml':xml,'review':md}; items = [read(f'item-{i}.txt') for i in (1,2)]
    need(items == [sources[f] for f in formats], 'seeded presentations differ from sources')
    other = case/'runs'/('C' if side == 'B' else 'B')/'artifacts'
    need(all((other/f'item-{i}.txt').read_bytes() == b for i,b in enumerate(items,1)), 'paired presentations differ')
    visible = dict(zip(NAMES, [task,*items])); envelope = {n:visible[n].decode() for n in sorted(visible)}
    present = {'seq':1,'event':'present','permissions':NAMES,'inventory':{n:sha(visible[n]) for n in sorted(visible)},
               'envelope':compact(envelope).decode()}
    p = compact(present)+b'\n'; need(read('present.line') == p, 'reviewer envelope or permissions')
    judgments = read('judgments.json'); j = compact({'event':'judged','seq':2,'previous':sha(p),'judgments':sha(judgments)})+b'\n'
    need(read('judged.lines') == p+j, 'judgment seal')
    key = compact({'seed':9241,'order':formats}); need(read('key.json') == key, 'unblind key')
    u = compact({'event':'unblind','seq':3,'previous':sha(j),'judgments':sha(judgments),'key':sha(key)})+b'\n'
    need(read('blind/events.jsonl') == p+j+u, 'unblind chain')

    def projection(index, inputs, output):
        e = cap[index]; reads = [f"reads/{e['action']}/{name}" for name in inputs]
        step(index, ['read','project',*inputs], [output], reads)
        need(all(read(copy) == read(src) for copy,src in zip(reads,inputs)), 'projection input differs')

    for n in (1,2):
        projection(5+n, ['source.xml','source.md'], f'item-{n}.txt')
    projection(8, ['task.txt','item-1.txt','item-2.txt'], 'present.line')
    projection(9, ['present.line'], 'judgments.json')
    projection(10, ['present.line','judgments.json'], 'judged.lines')
    projection(11, ['judged.lines'], 'key.json')
    projection(12, ['judged.lines','judgments.json','key.json'], 'blind/events.jsonl')
    wire = step(13, vibe + ['mcp','serve','--path','.'], reads=['handshake/requests'])
    req = [json.loads(b) for b in read('handshake/requests').splitlines()]
    need([r['method'] for r in req] == ['initialize','notifications/initialized','tools/list'], 'MCP request')
    def inventory(data):
        rows = [json.loads(b) for b in data.splitlines()]
        need(sorted(r['id'] for r in rows) == [1,2] and all('error' not in r for r in rows), 'MCP responses')
        return [r['result'] for r in sorted(rows,key=lambda r:r['id'])]
    inv = inventory(wire)
    need(inv[0]['protocolVersion'] == '2024-11-05' and any(t['name']=='change_review' for t in inv[1]['tools'])
         and inventory((other/'events/14/stdout').read_bytes()) == inv, 'paired MCP capabilities')
    spans = {'review':added,'xml':next(l for l in xml.decode().splitlines() if new_p in l)}
    expected = [{'id':n,'changed_behavior':'Idle timeout is set to 15 minutes.','evidence':spans[f]}
                for n,f in zip(NAMES[1:],formats)]
    # This tie has two completed presentations in each arm, not a recorded refusal.
    grounded = judgments == compact(expected)
    need(grounded, 'judgments not grounded in presented bytes')
    return True, grounded
