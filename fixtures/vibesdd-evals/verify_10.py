"""Check both native folds, including the XML result not covered by the literal oracle."""
import hashlib
import json
import re
import textwrap
import tomllib

ORACLE_SHA256 = 'beebb765139bb96999835ee130d8fa09380bc9dbb0eadd19852310f2d3d66607'
CONTROLS_SHA256 = '423fba9af52562969ee85d1d7edffa722592703a6aed940e36cd04eb1cf560d2'
SETUP_SHA256 = '6779e923184df3ae81e5d8fd2dc4c989e6b0a5eb802b4b4fc73c492003b737e8'
TASK_SHA256 = 'a742021a9a464cee1ba9ccb7e0fd3d32cc480dbb0d508d8ad77d28c73570284c'
ID = 'chg-0123456789abcdef0123456789abcdef'
LIMIT, PEER = ('spec://org.demo/eval/D#' + key for key in ('Limit', 'Peer'))
VIBE = ['vibe', '--offline', '--json']


def need(ok, reason):
    if not ok:
        raise ValueError(reason)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def unit(ext, raw, expected):
    """These small canonical documents differ only in the spelling of their one paragraph."""
    fragment = ('<Limit title="Limit" kind="req" key="Limit" label="domain:cash">\n'
                '  <status stage="spec" state="done"/>\n'
                f'  <relates verb="references" ref="{PEER}"/>\n  <p>Maximum is WORD.</p>\n</Limit>')
    if ext == 'xml':
        template = ('<?xml version="1.0" encoding="UTF-8"?>\n<spec xmlns="https://vibevm.org/spec/1">\n'
                    '  <title id="root">Domain</title>\n' + textwrap.indent(fragment, '  ') + '\n'
                    '  <Peer title="Peer">\n    <p>A live peer.</p>\n  </Peer>\n</spec>\n')
    else:
        template = ('# Domain {#root}\n\n## Limit {#Limit kind=req key="Limit" label="domain:cash"}\n'
                    f'@status:spec/done\n@relates:references {PEER}\n\nMaximum is WORD.\n\n'
                    '## Peer {#Peer}\n\nA live peer.\n\n')
    match = re.fullmatch(re.escape(template).replace('WORD', '(ten|nine)'), raw.decode())
    need(match, f'{ext} metadata or native document differs')
    need(match[1] == expected, f'{ext} wording differs')
    return 'sha256:' + sha(b'vibe-unit-digest-v1\0' + fragment.replace('WORD', match[1]).encode())


def verify(case, side):
    root = case/'runs'/side/'artifacts'
    read = lambda p: (root/p).read_bytes()
    events = json.loads(read('capture.json'))['events']
    names = ['pre-init', 'task', *(f'step-{i}' for i in range(1, 13)), 'handshake']
    need([e['action'] for e in events] == names, 'missing or unordered action')
    steps = iter(events)

    def action(cwd, argv, produced=(), reads=(), *, fold=False):
        e = next(steps)
        need((e['cwd'], e['argv']) == (cwd, argv), f"{e['action']} invocation differs")
        need(all(e[s]['path'] == f"events/{e['seq']}/{s}" for s in ('stdout', 'stderr')), 'stream binding')
        out = read(e['stdout']['path'])
        refused = e['exit'] != 0
        if refused:
            need(side == 'B' and fold and e['exit'] == 1, 'unexpected failure')
        need([r['path'] for r in e['read']] == list(reads) and
             [r['path'] for r in e['produced']] == ([] if refused else list(produced)), 'artifact binding')
        return out

    view = [r['path'] for r in events[0]['read']]
    need(bool(view) == (side == 'C') and all(p.startswith('scaffold/') for p in view), 'instruction exposure')
    action('.', ['read', 'instructional-view'], reads=view)
    action('.', ['read', 'task.txt'], reads=['task.txt'])
    need(read('task.txt') == (case/'input/task.txt').read_bytes() and sha(read('task.txt')) == TASK_SHA256 and
         sha((case/'input/setup.py').read_bytes()) == SETUP_SHA256, 'task or setup drift')
    pins, completed = [], True
    for ext, previous, after in [('xml', '.', 'xml-after.xml'), ('md', 'xml', 'D.md')]:
        file, before, delta, report = f'D.{ext}', f'{ext}-before.{ext}', f'{ext}-delta.toml', f'{ext}-apply.json'
        action(previous, ['read', 'chdir', ext])
        fmt = json.loads(action(ext, VIBE + ['spec', 'fmt', file], [before]))
        need(fmt['state'] == 'ok' and fmt['diagnostics'] == [] and [f['path'] for f in fmt['files']] == [file], 'format result')
        initial = unit(ext, read(before), 'ten')
        new = json.loads(action(ext, VIBE + ['change', 'new', '--id', ID, '--title', 'Limit']))
        need(new['change_id'] == ID and new['directory'] == f'vibevm/vibespecs/changes/{ID}', 'change creation')
        op = json.loads(action(ext, VIBE + ['change', 'op', 'retext', '--change', ID, '--op-id', 'op-001',
                                            '--target', LIMIT, '--body', 'Maximum is nine.', '--pin'], [delta]))
        row = dict(id='op-001', target=LIMIT, base=initial, payload='payload/op-001.xml', **{'class': 'retext'})
        need(op == dict(protocol='vibe-change-op/1', change=ID, operation=row, diagnostics=[]) and
             tomllib.loads(read(delta).decode()) == dict(schema=1, operation=[row]), 'pin report or initial delta differs')
        pins.append(initial)
        raw = action(ext, VIBE + ['change', 'apply', ID], [report, after], fold=True)
        fold = json.loads(raw)
        need(fold['protocol'] == 'vibe-fold-result/1' and fold['change'] == ID, 'fold report identity')
        if not (root/report).exists():
            operation, = fold['operations']
            need(fold['outcome'] == operation['outcome'] == 'refused' and operation['id'] == 'op-001' and
                 operation['code'] and not fold['files'] and fold['diagnostics'], 'not a bound fold refusal')
            completed, result = False, initial
        else:
            result = unit(ext, read(after), 'nine')
            need(read(report) == raw and fold['outcome'] == 'applied' and not fold['diagnostics'] and
                 fold['files'] == [f'vibevm/vibespecs/{file}'] and fold['operations'] ==
                 [dict(id='op-001', outcome='applied', code=None, result=result)], 'fold report or result digest differs')
        query = json.loads(action(ext, VIBE + ['units', '--address-prefix', LIMIT]))
        row, = query['units']
        need(query['protocol'] == 'vibe-units-report/1' and query['truncated'] is False and query['diagnostics'] == [] and
             (row['address'], row['kind'], row['key'], row['label'], row['digest']) == (LIMIT, 'req', 'Limit', 'domain:cash', result) and
             row['relations'] == [dict(verb='references', target=PEER, state='resolved')], 'unclean native read')
    need(pins[0] == pins[1], 'initial native pins differ')
    wire = action('md', ['vibe', '--offline', 'mcp', 'serve', '--path', '.'], reads=['handshake/requests'])
    requests = read('handshake/requests')
    peer = case/'runs'/('C' if side == 'B' else 'B')/'artifacts'
    need(requests == (peer/'handshake/requests').read_bytes() and [json.loads(r)['method'] for r in requests.splitlines()] ==
         ['initialize', 'notifications/initialized', 'tools/list'], 'MCP handshake differs')

    def inventory(data):
        rows = [json.loads(r) for r in data.splitlines()]
        need(sorted(r['id'] for r in rows) == [1, 2] and all(r['jsonrpc'] == '2.0' and 'error' not in r for r in rows), 'MCP replies')
        return {r['id']: r['result'] for r in rows}

    rpc = inventory(wire)
    need(rpc[1]['protocolVersion'] == '2024-11-05' and rpc[2]['tools'] and
         rpc == inventory((peer/events[-1]['stdout']['path']).read_bytes()), 'MCP capabilities differ')
    return True, completed
