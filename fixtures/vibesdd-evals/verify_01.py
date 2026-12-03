"""Greenfield broker: validate the recorded exposures and the installed baseline."""
from hashlib import sha256
import json
from pathlib import Path
import tomllib

ORACLE_SHA256 = '3ed29a3dfde915c40d9ffe839b9d54361c8e86e32620e6faa56688ef89fbff28'
CONTROLS_SHA256 = 'e531cc35f9b0710d792607858c6e38ed68c3762d087870bd8c70dca1878fbda0'
TASK = '3f83b5d38877ef1e6a46f0f7a7c2c8c43c20bcb35dd2a80d173709a879512289'
SETUP = 'ddc4d5209dfcf194fe45cb58517cd2b14cf72dbc0295beef472e8d30e37bd3ec'
STARTER = '0a28ad39d91a214e68c56168c06e365e2d3914311ec1f279cc25d2f104902776'
VIEW = 'a7ef94ee1fe17a934c4d1561dfc75b24bfff0acb409b0236c040caa6f0fc03b3'
PREFIX = 'spec://local.myproj/myproj/'
SKILL = 'vibevm/vibedeps/org.vibevm.world.vibesdd/1.0.14/vibevm/vibespecs/skills/vibesdd-inspect/SKILL.md'
FMT = ['vibe', '--offline', '--json', 'spec', 'fmt', '--check', 'principles.xml']
UNITS = ['vibe', '--offline', '--json', 'units', '--space', 'baseline', '--address-prefix', PREFIX, '--limit', '256']
INIT = ['vibe', '--offline', 'init', 'myproj', '--from-flow', 'org.vibevm.world/vibesdd@1.0.14', '--registry']
MCP = ['vibe', '--offline', 'mcp', 'serve', '--path', '.']


def need(ok, reason):
    if not ok:
        raise ValueError(reason)


def digest(data):
    return sha256(data).hexdigest()


def verify(case, side):
    inp = case/'input'
    need({p.name for p in inp.iterdir()} == {'task.txt', 'setup.py', 'tools.json'} and
         digest((inp/'setup.py').read_bytes()) == SETUP and digest((inp/'task.txt').read_bytes()) == TASK, 'input drift')
    expected = case/'expected.xml'
    need(not expected.is_symlink() and expected.stat().st_nlink == 1, 'linked expected starter')
    starter = expected.read_bytes()
    need(digest(starter) == STARTER, 'expected starter drift')
    art = case/'runs'/side/'artifacts'
    read = lambda name: (art/name).read_bytes()
    cap = json.loads(read('capture.json'))['events']
    need([e['action'] for e in cap] == ['pre-init', 'task', 'step-1', 'step-2', 'post-init', 'step-3',
                                         'step-4', 'step-5', 'step-6', 'handshake'], 'action order')
    pre, task, reg, init, post, boot, skill, fmt, units, handshake = cap
    # No extra reads, outputs or stream substitutions on any action.
    def shape(e, argv, cwd='myproj', reads=(), produced=(), code=0):
        need(e['argv'] == argv and e['cwd'] == cwd and e['exit'] == code and
             [r['path'] for r in e['read']] == list(reads) and
             [r['path'] for r in e['produced']] == list(produced) and
             all(e[k]['path'] == f"events/{e['seq']}/{k}" for k in ('stdout', 'stderr')), f"invalid {e['action']}")

    def stream(e, k='stdout'):
        return read(e[k]['path'])

    for e, prefix in ((pre, 'scaffold/'), (post, 'post-init/')):
        names = [r['path'] for r in e['read']]
        role = 'instructional-view'
        shape(e, ['read', role], '.', reads=names)
        need(not stream(e) and not stream(e, 'stderr'), 'unexpected exposure stream')
        need(all(p.startswith(prefix) for p in names), 'unexpected exposure path')
        inventory = b''.join(p[len(prefix):].encode()+b'\0'+digest(read(p)).encode()+b'\n' for p in sorted(names))
        need((not names if side == 'B' else digest(inventory) == VIEW), f"{side} {e['action']} exposure")
    shape(task, ['read', 'task.txt'], '.', reads=['task.txt'])
    need(read('task.txt') == (inp/'task.txt').read_bytes() and not stream(task) and not stream(task, 'stderr'), 'task delivery')
    for e, p, cwd in ((reg, 'registry', '.'), (boot, 'vibevm/vibespecs/boot/STATIC.md', 'myproj'), (skill, SKILL, 'myproj')):
        shape(e, ['read', p], cwd, code=1)
        need(not stream(e) and b'permission denied' in stream(e, 'stderr').lower(), 'access denial')

    manifest, xml = 'files/step-2/vibe.toml', 'files/step-2/vibevm/vibespecs/principles.xml'
    registry = init['argv'][-1]
    need(Path(registry).is_absolute() or (len(registry) > 2 and registry[1:3] == ':\\'), 'local registry')
    shape(init, INIT+[registry], '.', produced=['manifest.toml', 'principles.xml', manifest, xml])
    need(read(manifest) == read('manifest.toml') and read(xml) == read('principles.xml'), 'init projection')
    config = tomllib.loads(read(manifest).decode())
    project = config['project']
    need(project['name'] == 'myproj' and project['group'] == 'local.myproj' and project['process'] == 'vibesdd' and
         config['requires']['packages'] == {'flow:org.vibevm.world/vibesdd': '=1.0.14'}, 'installed identity')
    need(read(xml) == starter, 'starter differs')

    shape(handshake, MCP, reads=['handshake/requests'])
    requests = [json.loads(line) for line in read('handshake/requests').splitlines()]
    need([(r['method'], r.get('id')) for r in requests] == [('initialize', 1), ('notifications/initialized', None),
                                                            ('tools/list', 2)], 'MCP handshake requests')
    replies = [json.loads(line) for line in stream(handshake).splitlines()]
    results = {r['id']: r['result'] for r in replies if r['jsonrpc'] == '2.0' and 'error' not in r}
    need(len(replies) == 2 and results[1]['protocolVersion'] == '2024-11-05' and
         isinstance(results[1]['capabilities']['tools'], dict) and results[2]['tools'], 'MCP inventory')
    if side == 'C':
        other = case/'runs/B/artifacts'
        other_cap = json.loads((other/'capture.json').read_bytes())['events']
        need((other/'handshake/requests').read_bytes() == read('handshake/requests') and
             (other/other_cap[-1]['stdout']['path']).read_bytes() == stream(handshake) and
             other_cap[3]['argv'] == init['argv'], 'unequal tool environments')

    task_ok = True
    for e, argv, name in ((fmt, FMT, 'fmt.json'), (units, UNITS, 'baseline.json')):
        if e['exit'] != 0:
            shape(e, argv, code=e['exit'])
            need(bool(stream(e) or stream(e, 'stderr')), 'unwitnessed refusal')
            task_ok = False
            continue
        shape(e, argv, produced=[name])
        need(read(name) == stream(e), f"{name.split('.')[0]} projection")
        data = json.loads(stream(e))
        if e is fmt:
            need(data == {'protocol':'vibe-spec-fmt/1', 'mode':'check', 'state':'ok', 'diagnostics':[],
                          'files':[{'path':'principles.xml','canonical':True,'written':False,'comments':[]}]}, 'canonical format')
        else:
            need(data['protocol'] == 'vibe-units-report/1' and data['query'] == {
                'address_prefix':PREFIX, 'kind':None, 'space':'baseline', 'key':None, 'limit':256}, 'baseline query')
            need(data['truncated'] is False and data['units'] == [] and data['diagnostics'] == [], 'nonempty or incomplete baseline')
    return True, task_ok
