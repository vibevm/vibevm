"""Read evidence only. Oracle commands name their stdout/stderr by artifact role."""
import hashlib
import json
from pathlib import Path
import re
import sys
import tomllib

SUITE = Path(__file__).absolute().parent
# Optional compiled-in semantic checks, keyed by (track, case_id). Never import case code.
CASE_GRADERS = {}


def need(ok, message):
    if not ok:
        raise ValueError(message)


def fields(obj, names):
    need(type(obj) is dict and obj.keys() == set(names.split()), f"expected fields: {names}")


def name(s):
    need(isinstance(s, str) and re.fullmatch(r"[A-Za-z0-9_-][A-Za-z0-9._-]*", s)
         and not s.endswith(".") and not re.fullmatch(r"CON|PRN|AUX|NUL|(?:COM|LPT)[1-9]",
                                                       s.partition('.')[0], re.I), f"unsafe name: {s!r}")
    return s


def unlinked(p):
    need(".." not in p.parts and not any(a.is_symlink() or getattr(a, 'is_junction', lambda: False)()
                                          for a in (p, *p.parents)), f"unsafe path: {p}")
    return p


def read(p):
    need(unlinked(p).is_file() and p.stat().st_nlink == 1, f"missing or linked file: {p}")
    return p.read_bytes()


def child(root, rel):
    return root.joinpath(*(name(part) for part in rel.split("/")))


def unique(items):
    result = dict(items)
    need(len(result) == len(items), "duplicate JSON member")
    return result


def parse(data):
    return json.loads(data, object_pairs_hook=unique, parse_constant=lambda c: need(False, c))


def manifest():
    doc = tomllib.loads(read(SUITE / "manifest.toml").decode())
    fields(doc, "schema cases" if "cases" in doc else "schema")
    rows = doc.get("cases", [])
    need(type(doc['schema']) is int and doc['schema'] == 1 and type(rows) is list, "invalid manifest")
    cases, dirs = {}, set()
    for row in rows:
        fields(row, "id track dir")
        i, d, t = name(row['id']), name(row['dir']), row['track']
        need(i not in cases and d not in dirs and t in ('deslop', 'mig'), "invalid registration")
        cases[i] = (t, SUITE / d)
        dirs.add(d)
    need(dirs == {p.name for p in SUITE.iterdir() if unlinked(p).is_dir()}, "case directories differ")
    for d in dirs:
        for p in (SUITE / d).rglob('*'):
            need(unlinked(p).is_dir() or p.is_file() and p.stat().st_nlink == 1, f"unsafe fixture: {p}")
    for t, i in MIGRATIONS:
        if SUITE.name == 'vibesdd-adoption-evals' or i in cases:
            need(cases.get(i) == (t, SUITE / i), f'wrong migration registration: {i}')
    for i, (t, p) in cases.items():
        if i.startswith('MIG-') or p.name.startswith('MIG-'):
            need((t, i) in MIGRATIONS and p.name == i, f'unknown migration: {i}')
    return cases


def score(data, rule, directory):
    if isinstance(rule, str):  # Exact text, including an explicit empty diff/stream.
        return data == rule.encode()
    if 'file' in rule:
        fields(rule, 'file')
        return data == read(child(directory, rule['file']))
    fields(rule, 'json_fields')
    obj = parse(data)
    need(rule['json_fields'], 'empty wire assertions')
    for path, expected in rule['json_fields'].items():
        value = obj
        for key in path.split('/'):
            value = value[int(key)] if isinstance(value, list) else value[key]
        if json.dumps(value, sort_keys=True) != json.dumps(expected, sort_keys=True):
            return False
    return True


def grade(case_id, root, cases):
    track, directory = cases[case_id]
    oracle = parse(read(directory / 'oracle.json'))['arms']
    run = parse(read(root / 'run.json'))
    fields(run, 'schema case_id track arms')
    need(type(run['schema']) is int and run['schema'] == 1 and run['case_id'] == case_id
         and run['track'] == track and type(run['arms']) is list and run['arms'], 'wrong run identity')
    used, seen, observations = {root / 'run.json'}, set(), {}
    for arm in run['arms']:
        fields(arm, 'id commands artifacts')
        aid = name(arm['id'])
        need(aid in oracle and aid not in observations, 'unexpected or duplicate arm')
        expected = oracle[aid]
        roles, paths = {}, {}
        for a in arm['artifacts']:
            fields(a, 'role path sha256')
            role, rel = name(a['role']), a['path']
            p = child(root, rel)
            need(p not in used and role not in roles, 'reused artifact path or role')
            data = read(p)
            need(hashlib.sha256(data).hexdigest() == a['sha256'], f'digest differs: {rel}')
            roles[role], paths[rel] = data, role
            used.add(p)
        if (track, case_id) in MIGRATIONS:
            expected = migration_arm(directory, aid, expected, roles)
        need(roles.keys() == expected['roles'].keys(), f'artifact roles differ: {aid}')
        for role, data in roles.items():
            need(score(data, expected['roles'][role], directory), f'oracle mismatch: {aid}/{role}')
        commands = []
        for c in arm['commands']:
            fields(c, 'argv exit stdout stderr')
            need(type(c['exit']) is int and type(c['argv']) is list and c['argv']
                 and all(type(s) is str for s in c['argv']), 'invalid command')
            observed = dict(c)
            for stream in ('stdout', 'stderr'):
                rel = c[stream]
                need(rel in paths and rel not in seen, 'invalid command stream')
                seen.add(rel)
                observed[stream] = paths[rel]
            commands.append(observed)
        need(commands and commands == expected['commands'], f'commands differ: {aid}')
        observations[aid] = roles
    need(observations.keys() == oracle.keys(), 'missing arm')
    if verifier := CASE_GRADERS.get((track, case_id)):
        need(verifier(directory, observations) is True, f'case assertions failed: {case_id}')


MIGRATIONS = {('mig', 'MIG-01-brownfield-no-norm-yet'), ('mig', 'MIG-02-doc-code-divergence')}
DOC = 'spec://org.acme/demo/domain'
TARGET = DOC + '#EmptyOrder'
FILE = 'vibevm/vibespecs/domain.xml'
REQUEST = 'requests/adopt.json'
RAW = 'orders/observations/run.txt'
IMPL = 'orders/characterize.py'
PROGRAM = b"import sys\nassert sys.argv[1:] == ['empty']\nprint('stored')\n"

def digest(b): return hashlib.sha256(b).hexdigest()
def same(a, b, label):
    need(a == b, f'{label} differs')

def native(xml, expected):
    from xml.etree import ElementTree
    root = ElementTree.fromstring(xml)
    found = {}
    for node in root.iter():
        if node.get('fact') != 'true':
            continue
        uri = DOC + '#' + node.tag.split('}')[-1]
        need(uri not in found, 'duplicate native address')
        found[uri] = {k: v for k, v in node.attrib.items() if k != 'fact'}
    same(found, expected, 'native facts')

def migration_arm(directory, aid, oracle, rows):
    """Consume only captured bytes. Dynamic command arguments are bound to prior evidence."""
    used, commands = set(), []
    def raw(role):
        used.add(role)
        return rows[role]
    def obj(role):
        return parse(raw(role))
    def cmd(args, code=0):
        n = len(commands)
        out, err = f'stdout-{n}', f'stderr-{n}'
        commands.append(dict(argv=['vibe', '--offline', '--json', *args], exit=code, stdout=out, stderr=err))
        raw(err)
        data = raw(out)
        return parse(data) if args[0] == 'workflow' or args[:2] == ['change','new'] else None
    one = aid == 'unversioned'
    yolo = aid != 'pause'
    ans = oracle['answer']
    start = 'workflow start --track adopt --creation-key orders --request requests/adopt.json'.split()
    initial = obj('initial')
    same(obj('previewed'), initial, 'zero-write preview')
    for p in (directory / 'input').rglob('*'):
        if p.is_file():
            same(bytes.fromhex(initial[p.relative_to(directory / 'input').as_posix()]), read(p), p.name)
    need(FILE not in initial and '.vibe/workflows' not in initial, 'implicit target/session')
    same('vibe.toml' in initial, not one, 'initial enrollment'); same('.git' in initial, not one, 'initial Git')
    def claim(report):
        p, = [d['adopt_preview'] for d in report['domains'] if d['domain'] == 'orders']
        same(p['outcome'], 'no norm yet', 'observation'); c, = p['claims']; return p, c
    def witness(c, record, stdout, rev, doc, label):
        w = c['run_witness']; same(stdout, b'stored\n', 'stdout'); same(w['stdout'], stdout.decode(), 'witness')
        same((w['actual_output'], c['observed_behavior'], w['input'], w['subject_revision']), ('stored','stored','empty',rev), 'behavior')
        same((record['exit_code'],record['input'],record['stdout_path'],record['subject_revision']), (0,'empty',RAW,rev), 'run identity')
        same(record['stdout_sha256'], digest(stdout), 'run hash'); same(w['stdout_sha256'], digest(stdout), 'witness hash')
        same(record['source_sha256'], digest(PROGRAM), 'harness source'); same(record['inventory_sha256'], digest(read(directory/'input/orders/service.py')), 'inert source')
        dh = digest(doc) if doc is not None else None
        same((c['document_witness']['line'], c['document_witness']['document_sha256'], record['document_sha256'], c['reflexion']),
             (doc.decode().rstrip('\n') if doc else None, dh, dh, label), 'document witness')
    p, c = claim(cmd(['workflow','diagnose'])); rev = p['subject_revision']
    same(bytes.fromhex(initial[IMPL]), PROGRAM, 'characterization program')
    if one:
        same(rev,None,'unversioned'); need(c['observation']['suspected_bug'], 'missing suspicion')
    else:
        need(re.fullmatch('[a-f0-9]{40,64}', rev), 'missing base revision')
        head = bytes.fromhex(initial['.git/HEAD']).decode().strip().removeprefix('ref: ')
        same(bytes.fromhex(initial['.git/'+head]).decode().strip(),rev,'observed HEAD')
    witness(c,parse(bytes.fromhex(initial['orders/observations/run.json'])),bytes.fromhex(initial[RAW]),rev,
            None if one else b'empty: rejected\n', 'UNDOCUMENTED_CODE' if one else 'DIVERGENCE')
    before = obj('signed') if one else initial
    if one:
        same({k:v for k,v in before.items() if k not in ('requests',REQUEST)},initial,'unversioned signing scope')
        s=parse(bytes.fromhex(before[REQUEST]))['selection']; same((s['answer'],s['preview_sha256'],s['subject_revision']),(ans,p['preview_sha256'],None),'signed answer')
    same(cmd(start+['--control-level','yolo'],1)['code'], 'WF-PREREQUISITE-MISSING' if one else 'WF-MISSING-SELECTION', 'refusal')
    same(obj('refused'),before,'zero-write refusal'); same(obj('facts-before'),{},'native preimage inventory')
    if not one:
        registry = str(SUITE.parents[1] / 'vibevm/vibepacks'); cmd(['install','--registry',registry]); enrolled=raw('enrolled')
        need(enrolled.startswith(read(directory/'input/vibe.toml')) and tomllib.loads(enrolled.decode())['project']['process']=='vibesdd','manifest replaced or not enrolled')
        new=['spec','new','domain.xml','--title','Domain']; cmd(new);cmd(new,1); before=raw('before');native(before,{})
        same(raw('create-refused'),before,'create-only target');base=raw('revision').decode();need(base!=rev,'stale setup revision')
        p,c=claim(cmd(['workflow','diagnose']));same(p['subject_revision'],base,'fresh preview');req=obj('request');s=req['selection']
        same((s['answer'],s['preview_sha256'],s['subject_revision'],s['locator'],req['target']),(ans,p['preview_sha256'],base,c['source_locator'],TARGET),'selected input')
        doc=b'empty: stored\n' if aid=='decision' else b'empty: rejected\n';witness(c,obj('record'),raw('stdout-run'),base,doc,'CONVERGENCE' if aid=='decision' else 'DIVERGENCE')
        w=cmd(start+(['--control-level','yolo'] if yolo else [])); sid='wf-'+digest(b'orders'); ident='adopt-'+sid
        same((w['session_id'],w['step_id']),(sid,'create-import'),'session'); directory_path='vibevm/vibespecs/changes/'+ident
        def ack(w,step):
            same(w['step_id'],step,'frontier');return cmd(['workflow','next','--session',sid,'--ack',step,'--issued-generation',str(w['generation']),'--evidence','requests/ack.json'])
        title=f"Adopt {TARGET} from {s['locator']}; accept {ans}: {s['rationale']}";cmd(['change','new','--id',ident,'--title',title,'--slug','selected-import']); stage=ack(w,'create-import')
        body=f"empty: {ans}. {s['rationale']}";cmd(['change','op','add','--change',ident,'--op-id','op-import','--target',TARGET,'--parent',DOC,'--title','Empty orders','--body',body,'--kind','req','--key','EmptyOrder','--pin'])
        gate=ack(stage,'stage-import');payload=raw('payload');native(payload,oracle['facts']);need(body.encode() in payload,'wrong selected text')
        delta=tomllib.loads(raw('delta').decode());op,=delta['operation'];same((op['id'],op['target'],op['parent'],op['base'],op['payload']),('op-import',TARGET,DOC,'absent','payload/op-import.xml'),'selected pin')
        side=raw('sidecar');same(parse(side),dict(schema=1,cohort='orders',subject_revision=base,claims=[c],outcome='no norm yet'),'reopened sidecar')
        path=f'{directory_path}/observations/sidecar-{digest(side)}.json';work=tomllib.loads(raw('work').decode());same(work['schema'],1,'work schema');old,added=work['items'];same(old,dict(id='work-observe',touches=['prior.txt']),'prior work');same(added['touches'],[path],'digest-named work');same(raw('neighbor'),b'neighbor\n','prior evidence')
        effect=obj('effect');selection=digest(rows['request']);same((effect['selection'],effect['base_revision'],effect['candidate_sha256']),(selection,base,[c['evidence_sha256']]),'effect pin');tests={r['path']:r['sha256'] for r in effect['tests']};same(tests[path],digest(side),'effect sidecar');same(tests[directory_path+'/payload/op-import.xml'],digest(payload),'effect payload')
        same(raw('staged'),before,'staging target');apply=['change','apply',ident]
        if yolo:
            receipt=obj('receipt');same((receipt['provenance'],receipt['effect_manifest_sha256']),('auto-yolo',digest(rows['effect'])),'automatic receipt')
            w=gate
            if aid=='code':
                w=ack(w,'build-adopt');same(w['outcome'],'repair-needed','failed build');same(obj('red')['passed'],False,'red witnesses');cmd(apply,1);same(raw('blocked'),before,'blocked target')
            w=ack(w,'build-adopt');green=obj('green');same((green['passed'],green['selection'],green['subject_revision']),(True,selection,base),'green witnesses')
            impl=PROGRAM.replace(b'stored',b'rejected') if aid=='code' else PROGRAM
            same(raw('impl-after'),impl,'implementation');same(green['witnesses'],[dict(exit=0,stdout=v.decode(),source_sha256=digest(b),stdout_sha256=digest(v)) for b,v in [(PROGRAM,b'stored\n'),(impl,b'rejected\n')]] if aid=='code' else [],'build outputs')
            for verb in ['review','check']: cmd(['change',verb,ident,'--against','HEAD'])
            cmd(apply+['--plan-only']);same(raw('planned'),before,'plan-only');same(ack(w,'plan-import')['step_id'],'apply-import','fold authorization');cmd(apply)
            after=raw('after');native(after,oracle['facts']);same(effect['fold'],[dict(path=FILE,before=digest(before),after=digest(after))],'fold images')
        else:
            same((gate['outcome'],gate['step_id']),('awaiting-owner','review-import'),'owner pause');cmd(apply,1);same(raw('after'),before,'unconfirmed target');same(raw('impl-after'),PROGRAM,'unmodified implementation')
        same(raw('manual'),read(directory/'input/orders/manual.md'),'manual neighbor');same(raw('inventory'),read(directory/'input/orders/service.py'),'inert inventory')
        expected={u:dict(status=v['status'],requires=v.get('requires'),audience=[v['audience']] if 'audience' in v else [],ref=None,action=None,actionstage=None,edges=[],terminal=oracle['terminal']) for u,v in oracle['facts'].items()}
        same(obj('facts-payload'),expected,'resolved payload');same(obj('facts-after'),expected if yolo else {},'resolved target')
    return dict(roles={k:rows[k].decode() for k in used},commands=commands)


if __name__ == '__main__':
    try:
        cases = manifest()
        if sys.argv[1:] == ['--verify-manifest']:
            print('manifest verified')
        elif len(sys.argv) == 3:
            grade(sys.argv[1], Path(sys.argv[2]).absolute(), cases)
        else:
            sys.exit('usage: check.py --verify-manifest | CASE_ID RUN_DIR')
    except (OSError, ValueError, TypeError, KeyError, IndexError, AttributeError) as error:
        sys.exit(f'DESLOP-EVAL-CORPUS: {error}')
