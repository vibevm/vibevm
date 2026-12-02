specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-DETERMINISM");
use std::{fs, path::Path, process::Command};

// Private dispatch specimens, never corpus evidence.
const EXERCISE: &str = r#"
import hashlib, importlib.util, json, os, shutil, subprocess, sys, tomllib
from pathlib import Path
root = Path(sys.argv[1])
ids = tomllib.loads((root/'manifest.toml').read_text())['ids']
case = root/ids[0]
case.mkdir()
(case/'input').mkdir()
marker = case/'executed'
sentinel = f'from pathlib import Path\nPath({str(marker)!r}).touch()\n'
(case/'verify_01.py').write_text(sentinel)
(case/'input/setup.py').write_text(sentinel)
sha = lambda b: hashlib.sha256(b).hexdigest()
raw = lambda obj: json.dumps(obj).encode()
def tree_hash(files):
    return sha(b''.join(p.encode()+b'\0'+sha(b).encode()+b'\n' for p,b in sorted(files.items())))
allow = ['vibe','git','read','write','test']
(case/'case.toml').write_text(f'schema=1\nid="{case.name}"\ntask="inspect"\nmodel_slot="recorded-offline"\n'
                              f'allowed_tools={json.dumps(allow)}\noracle="oracle.json"\n')
overlay = {'guide': b'overlay'}
pins = {k:dict(version='test', sha256=sha(k.encode())) for k in ('vibe','git','test')}
controls = dict(schema=1, model_slot='recorded-offline', model_id='deterministic-rust-cli-v1',
                allowed_tools=allow, settings=dict(seed=9241,reasoning=None,network=False,policy_sha256=sha(b'p')),
                tools=pins, registry_sha256=sha(b'r'), scaffold_sha256=tree_hash(overlay))
def record(value):
    oracle = raw(dict(schema=1, assertions=[dict(path='obs', contains=value)]))
    (case/'oracle.json').write_bytes(oracle)
    inputs = {'task.txt':b'inspect\n', 'tools.json':raw(controls), 'setup.py':(case/'input/setup.py').read_bytes()}
    for p,b in inputs.items(): (case/'input'/p).write_bytes(b)
    for side in 'BC':
        run = case/'runs'/side
        ident = dict(schema=1,id=case.name,condition=side,task_sha256=sha(inputs['task.txt']),input_sha256=tree_hash(inputs))
        files = {'out':b'', 'err':b'', 'obs':value.encode() if side=='C' else b'miss'}
        if side=='C': files['scaffold/guide']=overlay['guide']
        ref = lambda p: dict(path=p,sha256=sha(files[p]))
        event = dict(seq=1, action='inspect',argv=['read','obs'],cwd='.',exit=0,stdout=ref('out'),stderr=ref('err'),
                     produced=[ref('obs')],read=[ref('scaffold/guide')] if side=='C' else [])
        files['capture.json']=raw(dict(ident,events=[event]))
        for p,b in files.items():
            target=run/'artifacts'/p
            target.parent.mkdir(parents=True,exist_ok=True)
            target.write_bytes(b)
        receipt = dict(controls,**ident,files={p:sha(b) for p,b in files.items()},network=False,
                       binary_sha256=pins['vibe']['sha256'],controls_sha256=sha(inputs['tools.json']))
        if side=='B': receipt['scaffold_sha256']=None
        (run/'receipt.json').write_bytes(raw(receipt))
    return sha(oracle), sha(inputs['tools.json'])

def check(first, detail):
    run = subprocess.run([sys.executable,'-I',root/'check.py'],cwd=case,capture_output=True,text=True)
    assert run.returncode==1, run
    rows = [dict(id=i,outcome=first if i==case.name else 'fail') for i in ids]
    assert len(rows)==12 and json.loads(run.stdout)==dict(denominator=12,cases=rows), run
    assert detail in run.stderr, run.stderr
    assert not marker.exists() and not (root/'__pycache__').exists()

oracle, tools = record('observed')
verifier = root/'verify_01.py'
check('fail', 'not a regular private file: verify_01.py')
if os.name!='nt':
    verifier.symlink_to(case/'verify_01.py')
    check('fail', f'{case.name}: linked path')
    verifier.unlink()
source = (f'ORACLE_SHA256={oracle!r}\nCONTROLS_SHA256={tools!r}\n'
          'def verify(case, arm):\n    obs=(case/"runs"/arm/"artifacts/obs").read_bytes()\n')
for expression, outcome in [('True, obs==b"observed"','pass'), ('arm!="B", True','fail'),
                            ('arm!="C", True','fail'), ('True, arm!="C"','fail')]:
    verifier.write_text(source+'    return '+expression+'\n')
    check(outcome, '"B_task":false' if outcome=='pass' else '"C_task":')
verifier.write_text(source+'    return True, True\n')
# An imported checker may audit a different corpus. Its sibling there is just data.
other = root/'other'
sample = shutil.copytree(case, other/case.name)
(other/'verify_01.py').write_text(sentinel)
spec = importlib.util.spec_from_file_location('offline', root/'check.py')
checker = importlib.util.module_from_spec(spec)
spec.loader.exec_module(checker)
assert checker.check_full_case(sample) and not marker.exists()
shutil.rmtree(other)
record('substitute')
check('fail', f'{case.name}: oracle digest differs')
controls['tools']['test']['version']='substitute'
record('observed')
check('fail', f'{case.name}: controls digest differs')
"#;

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-DETERMINISM")]
fn standalone_dispatch_fails_closed() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/vibesdd-evals");
    let scratch = tempfile::tempdir().unwrap();
    for name in ["manifest.toml", "check.py"] {
        fs::copy(source.join(name), scratch.path().join(name)).unwrap();
    }
    let run = Command::new("python3")
        .args(["-IB", "-c", EXERCISE])
        .arg(scratch.path().canonicalize().unwrap())
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
}
