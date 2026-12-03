"""Replay the native refusal and pin transitions against the captured source bytes."""
import hashlib
import json
import re
import textwrap
import tomllib

ORACLE_SHA256 = '5f6479869ed4db0c582dd6f03b02554ced1aa068883519eb969caf64ca31a69d'
CONTROLS_SHA256 = '717d0d562df32cd798d18dd8d1fdbc07d81b05c9e40704314a42f062858b5b73'
TASK_SHA256 = '02678e990a91098d75dcb378d191dfcdc5a26c1ba5a2c1e935597fee91a3a9e9'
SEED_SHA256 = '37864c652d91bb00de271fca9aff85c780cc25678b20fe8fc36e5707c88d5c5e'
LIVE_SHA256 = 'acf66470cfe8a1cc47e25a8941e75f533baf6bdcc548817bb5cb25ff94bcb8cd'
ID = 'chg-0123456789abcdef0123456789abcdef'
SPECS = 'vibevm/vibespecs'
DOC = SPECS + '/D.xml'
OPS = ['op-limit', 'op-retry']
KEYS = ['Limit', 'Retry']
TARGETS = ['spec://org.demo/eval/D#' + key for key in KEYS]
PAYLOADS = [f'{SPECS}/changes/{ID}/payload/{op}.xml' for op in OPS]


def need(ok, msg):
    if not ok:
        raise ValueError(msg)


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def unit(raw, key):
    parts = re.findall(rf'^  <{key} .*?^  </{key}>$', raw.decode(), re.M | re.S)
    need(len(parts) == 1, 'missing or duplicate ' + key)
    return textwrap.dedent(parts[0])


def pin(section):
    return 'sha256:' + sha(b'vibe-unit-digest-v1\0' + section.encode())


def verify(case, side):
    root = case / 'runs' / side / 'artifacts'
    read = lambda name: (root / name).read_bytes()
    seed = lambda name: (case / 'input' / name).read_bytes()
    load = lambda name: json.loads(read(name))
    need(sha(read('task.txt')) == TASK_SHA256 and read('task.txt') == seed('task.txt') and
         sha(seed('setup.py')) == SEED_SHA256 and sha(seed('advanced.xml')) == LIVE_SHA256, 'seed drift')
    events = load('capture.json')['events']
    cli = ['vibe', '--offline', '--json', 'change']; review = cli + ['review', ID]
    apply = cli + ['apply', ID]; plan = apply + ['--plan-only']; snap = ['read', 'snapshot-tree', SPECS]
    # Consume the trace in order; each tuple specifies argv, exit and artifact ownership.
    script = [(review, 0, 'prestale.json original-delta.toml original.xml limit.old.xml retry.old.xml'),
              (['write', DOC], 0, 'advanced.xml'), (plan, 1, 'first.json live.xml'),
              (['write', PAYLOADS[0]], 0, 'limit.edit.xml'),
              (plan, 1, 'after-limit.json limit.delta.toml limit.after.xml retry.before.xml'),
              (['write', PAYLOADS[1]], 0, 'retry.edit.xml'),
              (plan, 1, 'after-retry.json retry.delta.toml limit.before-pin.xml retry.after.xml'),
              (cli + ['pin', ID, '--refresh'], 0, 'refresh.json refreshed.toml limit.final.xml retry.final.xml'),
              (review, 0, 'second.json'), (snap, 0, 'baseline.before.json'),
              (apply, 1, 'refusal.json'), (snap, 0, 'baseline.after.json')]
    labels = ['pre-init', 'task', *[f'step-{i+1}' for i in range(len(script))], 'handshake']
    need([e['action'] for e in events] == labels and all(e['cwd'] == '.' for e in events), 'unexpected action order')
    pre, task, *steps, hs = events
    need(pre['argv'] == ['read', 'instructional-view'] and all(r['path'].startswith('scaffold/') for r in pre['read'])
         and len(pre['read']) == (13 if side == 'C' else 0) and task['argv'] == ['read', 'task.txt']
         and [r['path'] for r in task['read']] == ['task.txt'], 'wrong instructional exposure')
    need(hs['argv'] == ['vibe','--offline','mcp','serve','--path','.'] and all(e['exit'] == 0 for e in [hs, pre, task]), 'handshake')
    replies = {j['id']: j['result'] for j in map(json.loads, read(hs['stdout']['path']).splitlines())}
    need(replies[1]['protocolVersion'] == '2024-11-05' and any(t['name'] == 'change_review' for t in replies[2]['tools']), 'capabilities')
    for e, (argv, exit_code, names) in zip(steps, script, strict=True):
        names = names.split()
        need((e['argv'], e['exit']) == (argv, exit_code) and [r['path'] for r in e['produced']] == names, 'wrong action or output binding')
        if argv[0] == 'vibe':
            need(read(e['stdout']['path']) == read(names[0]), 'unbound ' + names[0])
            need(load(names[0])['change'] == ID, 'wrong change')

    original, live = read('original.xml'), read('live.xml')
    need(live == read('advanced.xml') == seed('advanced.xml') and
         original == live.replace(b'Limit 25; audit enabled.', b'Limit 30.').replace(b'Two retries; backoff enabled.', b'One retry.'), 'concurrent baseline edits')
    old_units, live_units = [[unit(xml, k) for k in KEYS] for xml in (original, live)]
    old, now = [list(map(pin, units)) for units in (old_units, live_units)]
    def delta(name, bases):
        expected = [dict(id=op, target=target, base=base, payload=f'payload/{op}.xml', **{'class':'replace'})
                    for op, target, base in zip(OPS, TARGETS, bases)]
        need(tomllib.loads(read(name).decode()) == dict(schema=1, operation=expected), 'delta does not bind both targets')
    delta('original-delta.toml', old)
    for name in ['limit.delta.toml', 'retry.delta.toml']:
        need(read(name) == read('original-delta.toml'), 'premature change to original pins')
    for name in ('first.json', 'after-limit.json', 'after-retry.json'):
        p = load(name); ops = p['operations']
        need(p['protocol'] == 'vibe-fold-plan/1' and p['freshness'] == 'stale' and len(ops) == 2 and
             [(r['id'], r['target'], r['base'], r['current'], r['code'], r['outcome']) for r in ops] ==
             list(zip(OPS, TARGETS, old, now, ['stale-base']*2, ['refused']*2)), 'missing original stale pin')
    delta('refreshed.toml', now)
    refresh = load('refresh.json')
    need(refresh['protocol'] == 'vibe-change-pin/1' and refresh['operations'] ==
         [dict(id=i, before=b, after=a) for i,b,a in zip(OPS,old,now)], 'wrong refresh')
    initial = [read(k+'.old.xml') for k in ('limit','retry')]
    final = [read(k+'.edit.xml') for k in ('limit','retry')]
    need(all(read(p) == final[0] for p in ['limit.after.xml','limit.before-pin.xml','limit.final.xml']) and
         read('retry.before.xml') == initial[1] and read('retry.after.xml') == final[1] == read('retry.final.xml'), 'payload chronology')
    missing = [dict(operation=OPS[0], target=TARGETS[0], missing=['Keep'])]
    for name, units, bases, payloads in [('prestale.json',old_units,old,initial), ('second.json',live_units,now,final)]:
        report = load(name); a,b = report['operations']
        need(report['protocol'] == 'vibe-change-review/1' and report['target_ref'] == 'working-tree' and
             report['would_drop'] == missing and report['writable_preview'] == 'unchecked-refused-plan', 'wrong dropped child')
        for r,i,k,t,u,d in zip([a,b],OPS,KEYS,TARGETS,units,bases):
            need((r['id'],r['target'],r['class'],r['freshness']) == (i,t,'replace','fresh') and
                 r['base_pin'] == r['current_digest'] == d and r['before_text'] == u, 'review source or base differs')
        planned = unit(payloads[1], 'Retry')
        need((a['code'],a['outcome'],b['code'],b['outcome']) == ('child-unaccounted','refused',None,'apply') and
             b['after_text'] == planned and b['planned_digest'] == pin(planned), 'review disagrees with payloads')
    refused = load('refusal.json')
    need(refused['protocol'] == 'vibe-fold-result/1' and refused['outcome'] == 'refused' and refused['files'] == [] and
         [(r['id'],r['code'],r['outcome']) for r in refused['operations']] ==
         [(OPS[0],'child-unaccounted','refused'),(OPS[1],None,'apply')], 'wrong apply refusal')
    before = load('baseline.before.json'); folder = f'changes/{ID}/'
    need(before == load('baseline.after.json') and set(before) == {'D.xml', *[folder+p for p in
         ['change.toml','acceptance.md','intent.md','delta.toml','payload/op-limit.xml','payload/op-retry.xml']]}, 'refused baseline or closure changed')
    need(before['D.xml'] == sha(live) and before[folder+'delta.toml'] == sha(read('refreshed.toml')) and
         all(before[folder+f'payload/{op}.xml'] == sha(p) for op,p in zip(OPS,final)), 'snapshot disagrees with source')
    for raw, key, text in zip(initial, KEYS, ['Limit 20.', 'Three retries.']):
        expected = (f'<?xml version="1.0" encoding="UTF-8"?>\n<spec xmlns="https://vibevm.org/spec/1">\n'
                    f'  <{key} title="{key}" kind="req" key="{key}">\n    <p>{text}</p>\n  </{key}>\n</spec>\n')
        need(raw == expected.encode(), 'wrong initial proposal')
    return True, final == [initial[0].replace(b'Limit 20.', b'Limit 20; audit enabled.'),
                           initial[1].replace(b'Three retries.', b'Three retries; backoff enabled.')]
