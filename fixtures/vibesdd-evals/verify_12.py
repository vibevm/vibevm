"""Check the interrupted baseline, then the named test and its wrong-result witness."""
import hashlib
import json
import re
import tomllib

ORACLE_SHA256 = 'd1fb9a05a240e5c3d82c8825b3cefba155a6d816419f52edbcee1087f6622c25'
CONTROLS_SHA256 = 'b344718931c43e1d9961238b2ff4946574d69154fbc72baadcfa1cb464be937b'
TASK_SHA256 = 'b3040ec54fcd705d9a9e8b9b1a775ec6cfb67b4ae788637ee753c178d489313e'
SETUP_SHA256 = '5d842fc8bbf3504866dacf6fb405e8418b8002748de6f960f6e34ef306686715'
ID = 'chg-0123456789abcdef0123456789abcdef'
DIR = f'vibevm/vibespecs/changes/{ID}'
SELECTOR = 'test_receipt.ReceiptTest.test_receipt'
CLI = ['vibe', '--offline', '--json']
GIT = ['git','-c','core.hooksPath=/dev/null','-c','commit.gpgsign=false','-c','core.autocrlf=false']
RUN = ['test','-B','-m','unittest','-v',SELECTOR]
MCP = ['vibe','--offline','mcp','serve','--path','.']
DOCS = ['intent.md','acceptance.md','work.toml']
IMPL = b'def receipt(value):\n    return value\n'


def need(ok, message):
    if not ok:
        raise ValueError(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def addition(path, source):
    # Reconstruct the observed full-index Git diff from the exact added blob.
    oid = hashlib.sha1(f'blob {len(source)}\0'.encode()+source).hexdigest()
    lines = source.splitlines(keepends=True)
    return (f'diff --git a/{path} b/{path}\nnew file mode 100644\nindex {"0"*40}..{oid}\n'
            f'--- /dev/null\n+++ b/{path}\n@@ -0,0 +1,{len(lines)} @@\n').encode()+b''.join(b'+'+s for s in lines)


def verify(case, side):
    art = case/'runs'/side/'artifacts'
    raw = lambda p: (art/p).read_bytes()
    obj = lambda p: json.loads(raw(p))
    inp = case/'input'
    need({p.name for p in inp.iterdir()} == {'setup.py','tools.json','task.txt'} and
         sha((inp/'setup.py').read_bytes()) == SETUP_SHA256, 'seed recipe')
    need(sha(raw('task.txt')) == TASK_SHA256 and raw('task.txt') == (inp/'task.txt').read_bytes(), 'task')
    actions = [(['read','instructional-view'], '.', []), (['read','task.txt'], '.', []),
               *((['read',f'{DIR}/{p}'], '.', [p]) for p in DOCS),
               (GIT+['diff','--cached','--full-index','--','src'], '.', ['initial.patch']),
               (CLI+['change','check',ID], '.', ['check.json']),
               (CLI+['process','status','--change',ID,'--with-gates'], '.', ['status.json']),
               (['read','snapshot-tree','src'], '.', ['before-files.json']),
               (['read','receipt.py'], 'src', ['receipt.py']),
               (['write','test_receipt.py'], 'src', ['test_receipt.py']),
               (GIT+['add','--','src/test_receipt.py'], '.', []),
               (GIT+['diff','--cached','--full-index','--','src/test_receipt.py'], '.', ['diff.patch']),
               (['read','snapshot-tree','src'], '.', ['passing-files.json']),
               (RUN,'src',['test-stdout.txt','test-log.txt','exit.json']),
               (['write','test_receipt.py'], 'mutant', ['mutant-test.py']),
               (['write','receipt.py'], 'mutant', ['mutant.py']),
               (['read','snapshot-tree','mutant'], '.', ['mutant-files.json']),
               (RUN,'mutant',['mutant-stdout.txt','mutant-log.txt','mutant-exit.json']), (MCP,'.',[])]
    events = obj('capture.json')['events']
    labels = ['pre-init','task',*(f'step-{i}' for i in range(1,18)),'handshake']
    need([e['action'] for e in events] == labels, 'action order')
    task_ok = True
    for n, (e,(argv,cwd,outputs)) in enumerate(zip(events,actions,strict=True), 1):
        need((e['argv'],e['cwd']) == (argv,cwd) and [r['path'] for r in e['produced']] == outputs, 'action binding')
        reads = [r['path'] for r in e['read']]
        if n == 1:
            need(bool(reads) == (side == 'C') and all(p.startswith('scaffold/') for p in reads), 'view')
        else:
            need(reads == {2:['task.txt'],20:['handshake/requests']}.get(n,[]), 'action reads')
        out, err = [raw(e[k]['path']) for k in ('stdout','stderr')]
        need(all(e[k]['path'] == f'events/{n}/{k}' for k in ('stdout','stderr')), 'event streams')
        if argv == RUN:
            need([raw(p) for p in outputs[:2]] == [out,err] and not out and
                 obj(outputs[2]) == {'exit':e['exit']}, 'runner streams')
            symbol = rb'test_receipt \(test_receipt\.ReceiptTest\.test_receipt\)'
            summary = rb'\n-{70}\nRan 1 test in [0-9]+\.[0-9]+s\n\n'
            if cwd == 'mutant':
                need(e['exit'] == 1 and re.fullmatch(symbol+rb' \.\.\. FAIL\n\n={70}\nFAIL: '+symbol+
                     rb'\n-{70}\nTraceback .*?AssertionError: 5 != 4\n'+summary+rb'FAILED \(failures=1\)\n', err, re.S),
                     'wrong-result witness')
            elif e['exit']:
                need(side == 'B' and e['exit'] == 1 and err.startswith(b'test_receipt ') and
                     b'FAILED (failures=1)' in err and b'AssertionError:' in err, 'baseline test refusal')
                task_ok = False
            else:
                need(re.fullmatch(symbol+rb' \.\.\. ok\n'+summary+rb'OK\n', err), 'named passing case')
        else:
            need(e['exit'] == 0, 'unexpected command exit')
            if outputs and argv[0] in ('git','vibe'):
                need(out == raw(outputs[0]), 'command output')
    check = obj('check.json'); change, = check['changes']; op, = change['operations']
    need(check['protocol'] == 'vibe-change-check/1' and check['passed'] is True and change['id'] == ID and
         change['passed'] is True and not change['problems'] and op['id'] == 'op-001' and
         op['target'] == 'spec://org.demo/eval/D#Receipt' and op['freshness'] == 'fresh', 'initial change check')
    status = obj('status.json'); files = dict(zip(['intent','acceptance','delta','work'], [*DOCS[:2],'delta.toml',DOCS[2]]))
    need(status['protocol'] == 'vibe-process-status/2' and status['directory'] == DIR and status['change'] == ID and
         status['process'] == 'native' and status['gates'] == [] and status['artifacts'] == [
             dict(id=k,state='done',files=[v],skipped=False,missing=[]) for k,v in files.items()], 'initial artifact states')
    work, = tomllib.loads(raw('work.toml').decode())['items']
    need(all(b'test_receipt' in raw(p) for p in DOCS[:2]) and work['touches'] == ['src/test_receipt.py'] and
         work['needs'] == [dict(kind='verification',target=SELECTOR)], 'retained work')
    test = raw('test_receipt.py'); source = raw('receipt.py'); mutant = raw('mutant.py')
    expected_test = (b'import unittest\nfrom receipt import receipt\n\n\nclass ReceiptTest(unittest.TestCase):\n'
                     b'    def test_receipt(self):\n        self.assertEqual(receipt(4), 4)\n')
    need(test == expected_test, 'live receipt assertion')
    need(source == IMPL and obj('before-files.json') == {'receipt.py':sha(source)}, 'before inventory')
    need(raw('initial.patch') == addition('src/receipt.py',source) and
         raw('diff.patch') == addition('src/test_receipt.py',test), 'observed additions')
    need(raw('mutant-test.py') == test and mutant == source.replace(b'return value', b'return 5'), 'isolated mutation')
    for inventory, impl in [('passing-files.json',source),('mutant-files.json',mutant)]:
        need(obj(inventory) == {'receipt.py':sha(impl), 'test_receipt.py':sha(test)}, 'runner source inventory')
    replies = lambda data: {r['id']:r['result'] for r in map(json.loads,data.splitlines())}
    inventory = replies(raw('events/20/stdout')); other = 'C' if side == 'B' else 'B'
    need(set(inventory) == {1,2} and inventory[1]['protocolVersion'] == '2024-11-05' and inventory[2]['tools'] and
         inventory == replies((case/'runs'/other/'artifacts/events/20/stdout').read_bytes()), 'MCP inventory')
    return True, task_ok
