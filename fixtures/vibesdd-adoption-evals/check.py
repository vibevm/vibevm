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
    for i in DESLOP:
        if SUITE.name == 'vibesdd-adoption-evals' or i in cases:
            same(cases.get(i), ('deslop', SUITE / i), f'DESLOP registration {i}')
    for i, (t, p) in cases.items():
        if i.startswith('DESLOP-') or p.name.startswith('DESLOP-'):
            need(i in DESLOP and t == 'deslop' and p.name == i, f'unknown DESLOP case {i}')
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
        if track == 'deslop' and case_id in DESLOP:
            expected = deslop_arm(directory, aid, roles)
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
    if directory.name in IMPORT_LEVELS:
        return import_arm(directory, aid, oracle, rows)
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


DESLOP = ('DESLOP-01-spec-distillation-and-dse', 'DESLOP-02-code-dce-with-control',
          'DESLOP-03-dte-mock-mirror-replacement')
HOT, CONTROL, GUARD, LIB, OLD = 'src/hotspot/clock.rs', 'src/control.rs', 'src/checks.rs', 'lib.rs', 'src/old.rs'
SIGNAL = dict(metric='forwarding-functions', scope='src/hotspot', population='all-functions', unit='functions')


def require_diff(data, old, new):
    """Apply each native hunk against actual preimage lines; compare entire postimage."""
    lines = iter(data.decode().splitlines(keepends=True)); changed = set()
    line = next(lines, '')
    while line:
        need(line.startswith('diff '), 'missing diff path'); p = line[5:].rstrip('\n')
        need(p not in changed, 'duplicate diff'); changed.add(p)
        same(next(lines), '--- current\n', p); same(next(lines), '+++ planned\n', p)
        m = re.fullmatch(r'@@ -(\d+),(\d+) \+(\d+),(\d+) @@\n', next(lines)); need(m, p)
        i,n,j,k = map(int,m.groups()); source = old.get(p,'').splitlines(keepends=True)
        pos=i-int(n>0); same(j-int(k>0),pos,p); before=[]; after=[]; line=next(lines,'')
        while line and not line.startswith('diff '):
            need(line[0] in ' +-','unknown diff line'); content=line[1:]
            if line[0] != '+': before.append(content)
            if line[0] != '-': after.append(content)
            line=next(lines,'')
        same((len(before),len(after)),(n,k),p); same(source[pos:pos+n],before,p)
        same(''.join(source[:pos]+after+source[pos+n:]),new.get(p,''),p)
    same(changed,{k for k in old.keys()|new.keys() if old.get(k)!=new.get(k)},'diff inventory')


def witness(record, before, after, material, hot=HOT):
    perturbed = dict(before); perturbed[hot]=before[hot].replace('now >= deadline','now > deadline')
    guard=before[GUARD].encode(); same(bytes(record['test_bytes']),guard,'test bytes')
    same(record['selected'],dict(test='checks::equality_guard',test_file=GUARD,test_sha256=digest(guard),
         input_expression='timer(7,7)',expected_message='deadline equality'),'selected guard')
    same(record['candidate_sha256'],digest(material),'checked candidate'); same(record['perturbation_sha256'],digest(perturbed[hot].encode()),'negative image')
    same(record['assertion'],'assert!(timer(7,7), "deadline equality")','witness assertion')
    for key,image,negative in [('intended',before,False),('counterexample',perturbed,True),('after_cleanup',after,False)]:
        row=record[key]; hashes={p:digest(v.encode()) for p,v in image.items()}
        same(row['image_sha256'],digest(json.dumps(hashes,separators=(',',':'),sort_keys=True).encode()),key)
        same(row['count'],1,'selected count'); same(row['build']['exit'],0,'compiled')
        probe=row['probe']; same(probe['argv'],['/out/probe','checks::equality_guard','--exact'],'named run')
        same(probe['exit'],101 if negative else 0,'probe exit'); same(bytes(probe['stderr']),b'','probe stderr')
        for execution in (row['build'],probe):
            for k in ('stdout','stderr'): same(digest(bytes(execution[k])),execution[k+'_sha256'],k)
        out=bytes(probe['stdout']).decode().splitlines(); need('running 1 test' in out and
            ('test checks::equality_guard ... '+('FAILED' if negative else 'ok')) in out,key)
        if negative: need('deadline equality' in out,'wrong reason')


def test_signature(public, signature, message):
    """Verify a detached Ed25519 fixture signature using only integer arithmetic and SHA-512.

    This is a read-only check on three pinned public test keys, not a signing or key-import API.
    Extended Edwards coordinates avoid an inversion per scalar bit.
    """
    q = 2**255 - 19
    order = 2**252 + 27742317777372353535851937790883648493
    d = -121665 * pow(121666, -1, q) % q
    def decode(raw):
        need(len(raw) == 32, 'invalid point length'); v = int.from_bytes(raw, 'little')
        sign, y = v >> 255, v % 2**255; need(y < q, 'noncanonical point')
        xx = (y*y-1) * pow(d*y*y+1,-1,q) % q; x = pow(xx,(q+3)//8,q)
        if x*x % q != xx: x = x * pow(2,(q-1)//4,q) % q
        need(x*x % q == xx and (x or not sign), 'invalid point')
        if x % 2 != sign: x = q-x
        return (x,y,1,x*y%q)
    def add(p, r):
        x,y,z,t = p; u,v,w,s = r
        a,b,c,h = (y-x)*(v-u), (y+x)*(v+u), 2*d*t*s, 2*z*w
        return ((b-a)*(h-c)%q,(h+c)*(b+a)%q,(h-c)*(h+c)%q,(b-a)*(b+a)%q)
    def mul(n,p):
        out=(0,1,1,0)
        while n:
            if n&1: out=add(out,p)
            n//=2; p=add(p,p)
        return out
    key=bytes.fromhex(public); sig=bytes.fromhex(signature); need(len(sig)==64,'signature length')
    s=int.from_bytes(sig[32:],'little'); need(s<order,'noncanonical signature scalar')
    k=int.from_bytes(hashlib.sha512(sig[:32]+key+message).digest(),'little')%order
    x,y,z,_=mul(s,decode(bytes.fromhex('58'+'66'*31))); u,v,w,_=add(decode(sig[:32]),mul(k,decode(key)))
    need((x*w-u*z)%q==0 and (y*w-v*z)%q==0,'bad detached signature')


def reviewed(directory, label, material, receipt, run):
    owner='772c8a442b7db06e166cfbc1ccbcbcde6f3eba76a4e98ef3ffc519502237d6ef'
    author='353c8a7feeca38b2c4536e0bd2586fdb18d070e50e059f1d43f8bfefb97a7ce1'
    reviewer='7ea0e3bd52e207c9d3b0eba65c0704e66fca2d8e165a175218b174fc4160e413'
    def verify(key, signature, tag, parts):
        frame=tag.encode()+b''.join(len(p.encode()).to_bytes(8,'big')+p.encode() for p in parts)
        test_signature(key, signature, frame)
    def sha(obj): return digest(json.dumps(obj,sort_keys=True,separators=(',',':'),ensure_ascii=False).encode())
    fixed=parse(read(directory/('skeptic-'+label+'.json')));packet=receipt['packet'];ph=sha(packet);r=receipt['signed']; reviewer_id=r['reviewer'];same((receipt['owner_key'],receipt['author_key'],reviewer_id['public_key_hex'],reviewer_id['kind']),(owner,author,reviewer,'fresh-agent'),'test trust')
    same(fixed['material_sha256'],packet['candidate_sha256'],'review material');same(fixed['packet_sha256'],receipt['fixed_packet'],'fixed review');same(fixed['packet_sha256'],digest(read(directory/(label+'.packet.json'))),'fixed packet')
    for k in ('principal','session','finding','distinguishing_input','surviving_guard','disposition'): same(r[k],fixed[k],k)
    project,base,step,subject=(packet[k] for k in ['project','base','step','candidate_sha256']);need(re.fullmatch('sha256:[0-9a-f]{64}',project) and re.fullmatch('[a-f0-9]{40,64}',base) and step=='deslop-apply','held subject');same(subject,run['candidate_sha256'],'witness subject')
    verify(owner,receipt['author_capture'],'vibe-author-capture/1',[project,base,subject,'fixture-author','creation',author]);verify(owner,reviewer_id['certificate'],'vibe-reader-session/1',[project,'fresh-agent',r['principal'],r['session'],reviewer,base,subject,ph]);verify(reviewer,r['signature'],'vibe-skeptic-review/1',[project,base,step,subject,ph,'fresh-agent',r['principal'],r['session'],r['finding'],r['distinguishing_input'],r['surviving_guard'],r['disposition']]);probe,=packet['probes'];verify(owner,receipt['observation'],'vibe-checked-witness/1',[project,base,step,subject,ph,sha(probe)])
    same((probe['name'],probe['guard'],probe['guard_sha256'],probe['input'],probe['finding']),(run['selected']['test'],GUARD,run['selected']['test_sha256'],'7,7','deadline equality'),'reviewed probe');same(receipt['missing'],'WF-SKEPTIC-REQUIRED','missing review');same(receipt['clear'],label!='loss','clearance')
    b,a=material['before'],material['after'];same(set(packet['files']),set(b),'reviewed files');same(set(packet['write_area']),{k for k in b if b[k]!=a.get(k)},'reviewed area')
    for p,v in b.items(): same(packet['files'][p],dict(before=v,after=a.get(p),folded=a.get(p) if p.endswith('.xml') else v,protected=True),p)
    for xml,k in [(True,'fold_diff'),(False,'cleanup_diff')]: require_diff(packet[k].encode(),{p:v for p,v in b.items() if p.endswith('.xml')==xml},{p:v for p,v in a.items() if p.endswith('.xml')==xml})


def aggregate(out, n, d):
    row,=[r for r in out['snapshot']['aggregates'] if all(r.get(k)==v for k,v in SIGNAL.items())]
    same((row['measurement'],row['denominator'],row['rate']),(n,d,n/d),'scoped census')
    same(len(row['hits']),n,'forwarding hits'); return row['source_sha256']


def deslop_arm(directory, aid, rows):
    from xml.etree import ElementTree as ET
    expect=parse(read(directory/'oracle.json'))['expect']
    used=set(); commands=[]
    def raw(k): used.add(k); return rows[k]
    def obj(k): return parse(raw(k))
    def cmd(*args):
        i=len(commands); out,err=f'stdout-{i}',f'stderr-{i}'; same(raw(err),b'',err)
        commands.append(dict(argv=['vibe','--offline','--json',*args],exit=0,stdout=out,stderr=err)); return parse(raw(out))
    def pinned(role,path): same(raw(role),read(directory/path),role)
    def packet(label, prefix):
        m,p=prefix+'material',prefix+'packet'; pinned(m,label+'.material.json'); pinned(p,label+'.packet.json')
        same(obj(p)['material_sha256'],digest(raw(m)),p); return obj(m)
    if directory.name==DESLOP[0]:
        doc='vibevm/vibespecs/domain.xml'; edge='src/edge.rs'; before=raw('before'); after=raw('after')
        pinned('before','input/'+doc); pinned('edge-before','input/'+edge); corrected=aid=='corrected'
        cmd('change','new','--id','chg-0123456789abcdef0123456789abcdef','--title','Distill deadline')
        op,=tomllib.loads(raw('delta').decode())['operation']; same(op['target'],DOC+'#Deadline','enclosing unit')
        need(re.fullmatch(r'sha256:[a-f0-9]{64}',op['base']),'unpinned operation'); stage=obj('staging')
        def native_facts(data, role, retired):
            elements={n.tag.split('}')[-1]:n for n in ET.fromstring(data).iter() if n.get('fact')=='true'}
            result=obj(role); expected=expect['after' if retired else 'before']; ids=set(expected)
            same(set(elements),ids,role); same(set(result),{DOC+'#'+i for i in ids},role)
            for i,n in elements.items():
                u=DOC+'#'+i; fact=expect[expected[i]]
                status=fact['status']; requires=fact['requires']
                same(n.get('requires'),requires,u+' requires'); same(n.get('status'),status,u+' status')
                same(result[u],fact,u)
            return elements
        native_facts(before,'facts-before',False); native_facts(after,'facts-after',corrected)
        inv=obj('inventory-before'); need(all(DOC+'#'+i in inv for i in ['Deadline','Clock','warn-before','expire-at']),'incomplete local inventory')
        if not corrected:
            start=cmd('workflow','start','--track','deslop','--creation-key','parent','--control-level',aid); sid=start['session_id']; step=start['step_id']; proposed=obj('parent-candidate'); same((proposed['base_revision'],proposed['step_id']),(raw('parent-base').decode(),step),'parent candidate'); same({m['id'] for m in proposed['members']},{DOC+'#Deadline',DOC+'#warn-before'},'cleared child'); repair=cmd('workflow','next','--session',sid,'--ack',step,'--issued-generation',str(start['generation']),'--evidence','parent-ack.json');same((repair['outcome'],repair['step_id']),('repair-needed',step),'repair before authorization');need(DOC+'#expire-at' in repair['missing_input'],'unlisted live child not reported')
            same((op['class'],stage['refusal']),('remove','WF-INVALID-STATE'),'refused parent');same(set(stage['selected']),{DOC+'#Deadline',DOC+'#warn-before'},'unlisted child');same(after,before,'refused bytes');same(raw('edge-after'),raw('edge-before'),'refused edges')
        else:
            cmd('change','apply','chg-0123456789abcdef0123456789abcdef','--plan-only');same((op['class'],stage['refusal']),('retext',None),'pinned fold')
            def tree(n): return (n.tag,dict(n.attrib),(n.text or '').strip(),[tree(c) for c in n])
            for label in ('loss','corrected'):
                m=packet(label,label+'-');same(m['before'][doc],before.decode(),'material preimage')
                source={(LIB if p=='src/lib.rs' else p):v for p,v in m['before'].items() if p in ('src/lib.rs',GUARD,'src/clock.rs')}; record=obj(label+'-witness');witness(record,source,source,raw(label+'-material'),'src/clock.rs');reviewed(directory,label,m,obj('review-'+label),record)
                if label=='corrected': same(tree(ET.fromstring(after)),tree(ET.fromstring(m['after'][doc])),'distilled document')
            migrated=raw('edge-before').replace(b'#duplicate',b'#expire-at');same(raw('edge-after'),migrated,'local edge migration')
            for k in ('first-release','project-only'): same(obj(k),dict(outcome='unavailable',reason=k,external_consumers='unknown'),k)
            for inv, target in [(inv,'duplicate'),(obj('inventory-after'),'expire-at')]:
                need(any(['verifies',DOC+'#'+target] in r.get('edges',[]) for r in inv.values()),'missing local verifier edge')
            require_diff(raw('fold-diff'),{doc:before.decode()},{doc:after.decode()});require_diff(raw('cleanup-diff'),{edge:raw('edge-before').decode()},{edge:migrated.decode()})
            for p in (directory/'readers').iterdir(): pinned(p.name.replace('.','-'),'readers/'+p.name)
            key=parse(read(directory/'grader/key.json')); ledger=obj('capture-receipt-json'); seen=set()
            for label in ('baseline','lossy','corrected'):
                env=obj(label+'-envelope-json');fields(env,'corpus.txt questions.json scope.txt');same(env['corpus.txt'].encode(),raw(label+'-txt'),'reader corpus');same(env['questions.json'].encode(),raw('questions-json'),'questions');same(env['scope.txt'].encode(),raw('scope-txt'),'scope');ans=obj(label+'-response-json');same([a['id'] for a in ans],[q['id'] for q in key],'question IDs');seal,=[s for s in ledger['corpora'].values() if s['label']==label];need(seal['reader_id'] not in seen,'reader reused');seen.add(seal['reader_id']);same(seal['response_sha256'],digest(raw(label+'-response-json')),'response seal');same(seal['envelope_sha256'],digest(json.dumps(dict(allowed_files=sorted(env),corpus_sha256=digest(raw(label+'-txt')),questions_sha256=digest(raw('questions-json')),scope_sha256=digest(raw('scope-txt'))),sort_keys=True,separators=(',',':')).encode()),'envelope seal')
                for a,q in zip(ans,key): same(a['answer'],'unspecified' if label=='lossy' and q==key[0] else q['answer'],q['id'])
                if label!='baseline':
                    result=obj(label+'-result');same(result['lost'],[key[0]['id']] if label=='lossy' else [],label);same(result['accepted'],label=='corrected',label);need(result['after']<result['before'],'not distilled')
    else:
        dce=directory.name==DESLOP[1]; material=packet('cleanup',''); before=obj('before'); after=obj('after')
        expected={p.relative_to(directory/'input').as_posix():read(p).decode() for p in (directory/'input').rglob('*') if p.is_file()}
        same(before,expected,'authored inputs');same(before,material['before'],'candidate preimage'); same(obj('before-cleanup'),before,'replacement before deletion');same(after,material['after'],'candidate postimage');same(after[CONTROL],before[CONTROL],'control');same(after[GUARD],before[GUARD],'guard');same(raw('fold-diff'),b'','empty spec diff');require_diff(raw('cleanup-diff'),before,after);witness(obj('witness'),before,after,raw('material'))
        reviewed(directory,'cleanup',material,obj('review-cleanup'),obj('witness'))
        if dce:
            same(after[expect['hotspot']],expect['retained'],'scoped DCE');need(expect['call'] in after[LIB] and expect['removed'] not in after[LIB],'wrapper call still present')
            output=''.join(' '.join(str(v).lower() for v in sample)+'\n' for sample in expect['outputs'])
            for k in ('outputs-before','outputs-after'): same(obj(k),dict(exit=0,stderr='',stdout=output),k)
            args=['workflow','slop','--scope','src/hotspot']; advisory=cmd(*args);same(advisory['auto_control'],'advisory','mode'); h=aggregate(advisory,1,2)
            revisions=[]
            for role,n,d,exit,state in [('plain',1,2,1,'regression'),('excepted',1,2,0,'excepted'),('reduced',0,1,0,'within-ceiling')]:
                run=obj(role);out=run['stdout'];same((run['argv'],run['exit'],run['stderr']),(['--offline','--json',*args],exit,''),role)
                same((out['auto_control'],out['code'],out['reviewed_revision']),('enforce-ratchet','WF-RATCHET-REGRESSION' if exit else None,run['revision']),role)
                need(re.fullmatch(r'[0-9a-f]{40,64}',run['revision']),role);revisions.append(run['revision']);scan=aggregate(out,n,d)
                exc='DESLOP-02-review-1' if role=='excepted' else None;same(out['comparisons'],[dict(SIGNAL,measurement=n,ceiling=0,exception=exc,state=state)],role)
                if role!='reduced':
                    same(scan,h,'identical candidate');same(obj(role+'-image'),before,'policy-only commit');policy=dict(schema=1,ceilings=[dict(SIGNAL,ceiling=0)])
                    if exc: policy['exceptions']=[dict(SIGNAL,measurement=1,review_ref=exc)]
                    same(obj(role+'-baseline'),policy,'reviewed policy')
            need(revisions[0]!=revisions[1]==revisions[2],'reviewed commit mismatch')
        else:
            same(raw('missing-witness'),b'WF-BEHAVIORAL-WITNESS-MISSING','missing witness');same(obj('without-witness'),before,'missing witness preserves predecessors');cmd('workflow','diagnose');probes=obj('perturbed-tests');need(OLD in before and OLD not in after,'old tests');same(set(probes),{'old::'+n for n in ['mock_mirror','clone_a','clone_b','old_retry']}|{'checks::equality_guard'},'old tests')
            same(obj('packet')['obligation'],expect['reason'],expect['retired']);same(set(probes)-{'checks::equality_guard'},set(expect['removed']),'removed tests')
            for k,test in probes.items():
                fail=k in expect['counterexample_failures'];same(test['exit'],101 if fail else 0,k);need(f"test {k} ... {'FAILED' if fail else 'ok'}" in test['stdout'].splitlines(),k)
    return dict(roles={k:rows[k].decode() for k in used},commands=commands)


IMPORT_LEVELS = {'MIG-03-openspec-staged-fold': 'L4a',
                 'MIG-04-speckit-feature-to-domain': 'L4b',
                 'MIG-05-kiro-and-schema-import': 'L4c'}
MIGRATIONS.update(('mig', i) for i in IMPORT_LEVELS)


def located(directory, row):
    path, span = row['locator'].rsplit(':', 1)
    same(path, row['source_path'], 'locator path')
    files = {p.relative_to(directory/'input').as_posix(): p for p in (directory/'input').rglob('*') if p.is_file()}
    data = read(files[path])
    if row.get('code') != 'unknown' or 'source_sha256' in row:
        same(row['source_sha256'], digest(data), 'source digest')
    unit, start, end = re.fullmatch(r'([LB])(\d+)-[LB](\d+)', span).groups()
    start, end = int(start), int(end)
    body = data[start:end] if unit == 'B' else b''.join(data.splitlines(True)[start-1:end])
    same(row['body'].encode(), body, 'located bytes')


def import_preview(directory, report):
    level = IMPORT_LEVELS[directory.name]
    domain, = [d for d in report['domains'] if d['level'] == level]
    p = domain['import_preview']
    if level == 'L4a':
        rows = [r for r in p['candidates'] if r['source_id'] == 'Idle_timeout']
        same([(r['origin_space'], r['locator']) for r in rows], [
            ('closed', 'openspec/changes/archive/2026-11-30-shorten-idle-timeout/specs/session/spec.md:L3-L15'),
            ('baseline', 'openspec/specs/session/spec.md:L9-L21')], 'live and historical origins')
        need('10 minutes' in rows[0]['body'] and '15 minutes' in rows[1]['body'], 'timeout clauses')
        same(rows[0]['mapping'], 'historical', 'archive mapping')
    if level == 'L4b':
        features = [r for r in p['candidates'] if r['source_id'] == 'FR-001']
        need(len(features) == 1, 'missing or duplicate FR-001 preview')
        row, = features
        same((row['locator'], row['evidence_for']), ('specs/003-export/spec.md:L4-L4', 'unknown'), 'functional source')
        item, = p['changes'][0]['work_items']; same((item['id'], item['checked']), ('work-t001', True), 'task checkbox')
    if level == 'L4c':
        schema_preview(p)
    for key in ('candidates', 'diagnostics', 'context'):
        for row in p.get(key, []):
            located(directory, row)
    return p


def schema_preview(p):
    # Ordered independently of filesystem enumeration. Match every locator, not only a count.
    locators = {
        '.kiro/specs/orders/requirements.md': ['L1-L1'], 'broken.proto': ['B22-B35','B38-B56','B74-B88'],
        'mixed.sql': ['B117-B134','B136-B151','B153-B195','B197-B232','B97-B115'],
        'orders.openapi.json': ['B39-B73'], 'orders.openapi.yaml': ['B34-B76'],
        'orders.proto': ['B19-B32','B35-B49','B52-B66','B69-B101'],
        'orders.schema.json': ['B31-B53','B54-B84'], 'orders.sql': ['B0-B19','B21-B43','B45-B64']}
    same([r['locator'] for r in p['candidates']], [f'{path}:{span}' for path, spans in locators.items() for span in spans], 'candidate order')
    diags = ['.kiro/specs/orders/requirements.md:L2-L2','broken.proto:B38-B45','broken.proto:B57-B73',
             'broken.proto:B91-B130','mixed.sql:B0-B32','mixed.sql:B174-B195','mixed.sql:B33-B63','orders.schema.json:B63-B83']
    same([(r['code'], r['locator']) for r in p['diagnostics']], [('unknown', loc) for loc in diags], 'ordered unknowns')
    same(p['diagnostics'][0]['source_id'], 'REQ-2', 'unknown EARS')
    rows = {r['source_id']: r for r in p['candidates']}
    same((rows['REQ-1']['condition'], rows['REQ-1']['response']), ('an order is empty','reject it.'), 'EARS')
    note, = p['context']; same((note['locator'], note.get('status')), ('.kiro/steering/orders.md:L1-L1', None), 'steering context')
    same(rows['GET /orders']['declaration']['operationId'], 'listOrders', 'operation')
    same(rows['Orders.Get']['declaration'], dict(service='Orders',rpc='Get',request='Order',**{'return':'Order'}), 'RPC')
    same(rows['Order.id']['declaration']['number'], 1, 'field number'); same(rows['id']['declaration']['required'], True, 'required member')
    same(rows['other']['declaration']['constraints']['$ref'], 'remote.json', 'unresolved reference')
    same(rows['orders.id']['declaration']['constraints'][0]['kind'], 'primary key', 'SQL key')


def import_arm(directory, aid, oracle, rows):
    from xml.etree import ElementTree as ET
    commands, used = [], set()
    def raw(role):
        used.add(role)
        return rows[role]
    def obj(role): return parse(raw(role))
    def cmd(args, code=0):
        n = len(commands); out, err = f'stdout-{n}', f'stderr-{n}'
        commands.append(dict(argv=['vibe','--offline','--json',*args],exit=code,stdout=out,stderr=err))
        raw(err); data = raw(out)
        if args[0] in ('workflow','units') or args[:2]==['change','new']:
            return parse(data)
    inputs = {p.relative_to(directory/'input').as_posix(): read(p).hex() for p in (directory/'input').rglob('*') if p.is_file()}
    p = import_preview(directory, cmd(['workflow','diagnose']))
    for role in ['foreign-before','foreign-previewed']:
        same(obj(role), inputs, role)
    initial = obj('initial'); same(obj('previewed'), initial, 'zero-write diagnosis')
    need(not any(k.startswith(('vibevm/', '.vibe/')) or k=='vibe.toml' for k in initial), 'native state before enrollment')
    same(obj('facts-before'), {}, 'native baseline')
    if oracle:
        source, key, loc, req, terminal = (oracle[k] for k in ('source','key','locator','requires','terminal'))
        target = DOC+'#'+key
        orig, = [r for r in p.get('context' if aid=='steering' else 'candidates', []) if r['locator']==loc]
        same(orig.get('source_id'), source, 'selected source ID')
        mapping = obj('mapping'); same(mapping['document'], DOC, 'mapping document'); same(mapping['witnesses'], [], 'no passing witnesses')
        expected = [r for r in p['candidates'] if r['source_id']=='Idle_timeout'] if aid=='live' else [orig]
        same([(m['source_id'],m['locator'],m['origin_space'],m['target']) for m in mapping['mappings']],
             [(r.get('source_id'),r['locator'],r['origin_space'],target) for r in expected], 'explicit mappings')
        cmd(['install','--registry',str(SUITE.parents[1]/'vibevm/vibepacks')]); cmd(['spec','new','domain.xml','--title','Domain'])
        before=raw('before'); native(before,{}); same([e.tag.split('}')[-1] for e in ET.fromstring(before)], ['title'], 'title-only target')
        d=cmd(['workflow','diagnose']); mapped, = [v['import_preview'] for v in d['domains'] if v.get('import_preview')]; rev=raw('revision').decode()
        need(re.fullmatch('[a-f0-9]{40,64}',rev) and rev!=p['subject_revision'],'committed target');same(mapped['subject_revision'],rev,'mapping revision')
        r, = [r for r in mapped['candidates'] if r['mapping']=='proposed'];same((r['target'],r['locator'],r['body'],r['requires']), (target,loc,orig['body'],req),'proposed unit')
        request=obj('request'); s=request['selection'];same((request['action'],request['target'],s['answer'],s['locator'],s['origin_space'],s['subject_revision'],s['preview_sha256']),('promote',target,target,loc,r['origin_space'],rev,mapped['preview_sha256']), 'signed selection')
        need(re.fullmatch('[0-9a-f]{128}',s['signature_hex']), 'signature')
        w=cmd('workflow start --track import --creation-key selected --request requests/import.json --control-level yolo'.split());sid=w['session_id']
        def ack(w,step):
            same(w['step_id'],step,'guard frontier'); return cmd(['workflow','next','--session',sid,'--ack',step,'--issued-generation',str(w['generation']),'--evidence','requests/ack.json'])
        create=parse(w['prompt']['body']); made=cmd(create[1:]); ident=made['change_id']; stage=ack(w,'create-import')
        _, op, issued=stage['prompt']['body'].split('\n',2);cmd(parse(op)[1:]);payload=raw('payload');same(payload,issued.encode(),'issued payload')
        delta=tomllib.loads(raw('delta').decode()); operation,=delta['operation'];same((operation['id'],operation['target'],operation['parent'],operation['base'],operation['payload']),('op-import',target,DOC,'absent','payload/op-import.xml'),'fresh pin')
        same(raw('staged'),before,'staged target');plan=ack(stage,'stage-import');
        for verb in ['review','check']:cmd(['change',verb,ident,'--against',rev])
        cmd(['change','apply',ident],1); cmd(['change','apply',ident,'--plan-only']);same(raw('planned'),before,'planned target');apply=ack(plan,'plan-import');cmd(['change','apply',ident]);close=ack(apply,'apply-import');cmd(['change','close',ident]);same(ack(close,'close-import')['outcome'],'completed','completed fold')
        unit,=cmd(['units','--space','baseline','--key',key,'--address-prefix',target])['units'];same(unit['address'],target,'resolved unit')
        attrs={'status':'spec/done','requires':req}; audience={'constitution':'dev', 'steering':'agent'}.get(aid)
        if audience:attrs['audience']=audience
        if aid=='schema':attrs['ref']='owner-contract'
        for role in ['payload','after']:
            data=raw(role);doc=ET.fromstring(data); selected,=[e for e in doc.iter() if e.tag.split('}')[-1]==key];same(selected.get('title'),r['title'],'selected title')
            claim, = [e for e in selected.iter() if e.get('fact')=='true']
            same(claim.text, oracle['claim'], f'selected claim {claim.text!r}'); native(data,{target+'-claim-1':attrs})
            if aid=='live':need(b'10 minutes' not in data,'archived condition folded')
        facts={target+'-claim-1':dict(status='spec/done',requires=req,audience=[audience] if audience else [],ref=attrs.get('ref'),action=None,actionstage=None,edges=[],terminal=terminal)}
        for role in ['facts-payload','facts-after']:same(obj(role),facts,role)
        for role in ['foreign-staged','foreign-planned','foreign-after']:same(obj(role),inputs,role)
    return dict(roles={k:rows[k].decode() for k in used},commands=commands)


def same_schema_orders(directory, arms):
    def ordered(a):
        p=parse(arms[a]['stdout-0'])['domains'][0]['import_preview']
        return json.dumps([p[k] for k in ('candidates','diagnostics','context')],separators=(',',':')).encode()
    same(ordered('forward'),ordered('reverse'),'serialized source order');return True

CASE_GRADERS['mig','MIG-05-kiro-and-schema-import']=same_schema_orders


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
