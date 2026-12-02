specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-DETERMINISM");
use serde_json::Value;
use std::{fs, path::Path, process::Command};

// Synthetic parser specimens only. The exercise never writes to the repository.
const SPECIMENS: &str = r#"
import hashlib, importlib.util, json, shutil, sys, tomllib
from pathlib import Path
root = Path(sys.argv[1])
spec = importlib.util.spec_from_file_location('offline', root / 'check.py')
checker = importlib.util.module_from_spec(spec)
spec.loader.exec_module(checker)
ids = tomllib.loads((root / 'manifest.toml').read_text())['ids']
for i in ids: (root / i).mkdir()
case = root / ids[0]
allow = ['vibe','git','read','write','test']
sha = lambda b: hashlib.sha256(b).hexdigest()
raw = lambda obj: json.dumps(obj).encode()
def save(p, data):
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_bytes(data if isinstance(data, bytes) else raw(data))
def hashes(files):
    return {p:sha(b) for p,b in files.items()}
def tree_hash(files):
    return sha(b''.join(p.encode()+b'\0'+h.encode()+b'\n' for p,h in sorted(hashes(files).items())))
task = 'Synthetic parser task.'
ident = {'schema':1,'id':ids[0],'task_sha256':sha((task+'\n').encode())}
settings = dict(seed=9241,reasoning=None,network=False,policy_sha256=sha(b'policy'))
tools = {k:dict(version='synthetic',sha256=sha(k.encode())) for k in ('vibe','git','test')}
overlay = {'guide.txt':b'Synthetic overlay'}
controls = dict(schema=1, model_slot='recorded-offline', model_id='deterministic-rust-cli-v1',
    allowed_tools=allow, settings=settings, tools=tools, registry_sha256=sha(b'closure'), scaffold_sha256=tree_hash(overlay))
inputs = {'task.txt':(task+'\n').encode(), 'tools.json':raw(controls)}
ident['input_sha256'] = tree_hash(inputs)
for p,b in inputs.items(): save(case/'input'/p,b)
save(case/'case.toml', ('schema = 1\nid = '+raw(ids[0]).decode()+'\ntask = '+raw(task).decode()+
    '\nmodel_slot = "recorded-offline"\nallowed_tools = '+json.dumps(allow)+'\noracle = "oracle.json"\n').encode())
report = b'{"a/b":{"~key":[true,null]}}'
rows = [dict(path='result.json',pointer='/a~1b/~0key/0',equals=True),
        dict(path='result.json',pointer='/a~1b/~0key',count=2),
        dict(path='result.json',sha256=sha(report)),dict(path='result.json',contains='null')]
def record(side, mutation=''):
    directory = case/'runs'/side
    if directory.exists(): shutil.rmtree(directory)
    b = side=='B'
    identity = dict(ident,condition=side)
    files = {'out':b'', 'err':b'', 'result.json':report}
    if not b or mutation=='B scaffold': files['scaffold/guide.txt'] = overlay['guide.txt']
    if b and mutation=='measured miss': files['result.json'] = b'{}'
    if b and mutation=='refusal': del files['result.json']; files['err']=b'synthetic refusal'
    if not b and mutation=='overlay': files['scaffold/guide.txt']=b'drift'
    if not b and mutation=='duplicate JSON': files['result.json']=b'{"a":0,"a":1}'
    ref = lambda p: dict(path=p,sha256=sha(files[p]))
    event = dict(seq=1,action='inspect',argv=['vibe','units'],cwd='.',exit=int(b and mutation=='refusal'),
        stdout=ref('out'),stderr=ref('err'),produced=[ref('result.json')] if 'result.json' in files else [],
        read=[ref('scaffold/guide.txt')] if 'scaffold/guide.txt' in files else [])
    if b and mutation=='relabeled': event['argv']=['vibe','--version']
    if b and mutation=='irrelevant':
        event.update(action='version',argv=['vibe','--version'],produced=[]); del files['result.json']
    if not b and mutation=='bad seq': event['seq']=2
    if not b and mutation=='stream reuse': event['stderr']=event['stdout']
    files['capture.json']=raw(dict(identity,events=[event]))
    receipt=dict(controls,**{'scaffold_sha256':controls['scaffold_sha256'] if not b else None})
    receipt.update(identity,files=hashes(files),network=False,binary_sha256=tools['vibe']['sha256'],controls_sha256=sha(inputs['tools.json']))
    if mutation=='both binary' or (not b and mutation=='binary'): receipt['binary_sha256']=sha(b'other')
    if not b and mutation=='overlay': receipt['scaffold_sha256']=tree_hash({'guide.txt':files['scaffold/guide.txt']})
    if b and mutation=='B scaffold': receipt['scaffold_sha256']=controls['scaffold_sha256']
    if not b and mutation=='settings': receipt['settings']=dict(settings,seed=1)
    if not b and mutation=='tools': receipt['tools']=dict(tools,test=tools['git'])
    if not b and mutation in ('task_sha256','input_sha256','controls_sha256','model_id'): receipt[mutation]='x'*64
    for p,data in files.items(): save(directory/'artifacts'/p,data)
    save(directory/'receipt.json',receipt)
    if b and mutation=='no B capture': (directory/'artifacts/capture.json').unlink()
    if not b and mutation=='missing file': (directory/'artifacts/err').unlink()
for mutation in ('valid','measured miss','refusal','irrelevant','relabeled','missing file','no B capture','both binary','binary',
    'settings','tools','task_sha256','input_sha256','controls_sha256','model_id','overlay','B scaffold',
    'bad seq','stream reuse','duplicate JSON','missing C assertion','wrong value','wrong pointer','wrong hash',
    'escape','duplicate assertion','empty oracle','malformed pointer','bad index','null vs missing'):
    preds=[dict(a) for a in rows]
    if mutation=='missing C assertion': preds[0]['path']='absent.json'
    if mutation=='wrong value': preds[0]['equals']=1
    if mutation=='wrong pointer': preds[0]['pointer']='/wrong'
    if mutation=='wrong hash': preds[2]['sha256']=sha(b'wrong')
    if mutation=='escape': preds[0]['path']='../result.json'
    if mutation=='duplicate assertion': preds.append(preds[0])
    if mutation=='empty oracle': preds.clear()
    if mutation=='malformed pointer': preds[0]['pointer']='/~~01'
    if mutation=='bad index': preds[0]['pointer']='/a~1b/~0key/00'
    if mutation=='null vs missing': preds[0].update(pointer='/absent',equals=None)
    save(case/'oracle.json',dict(schema=1,assertions=preds))
    for side in 'BC': record(side,mutation)
    ok=checker.check_case(case)
    assert ok == (mutation in ('valid','measured miss','refusal')), mutation
"#;

fn report(root: &Path) -> (Vec<u8>, String) {
    let run = Command::new("python3")
        .args(["-IB", "check.py"])
        .current_dir(root)
        .output()
        .unwrap();
    assert_eq!(run.status.code(), Some(1));
    let json: Value = serde_json::from_slice(&run.stdout).unwrap();
    assert_eq!(json["denominator"], 12);
    let rows = json["cases"].as_array().unwrap();
    assert_eq!(rows.len(), 12);
    for (n, row) in rows.iter().enumerate() {
        assert!(
            row["id"]
                .as_str()
                .unwrap()
                .starts_with(&format!("EVAL-{:02}-", n + 1))
        );
        assert_eq!(row["outcome"], "fail");
    }
    (run.stdout, String::from_utf8(run.stderr).unwrap())
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-DETERMINISM")]
fn offline_grader_rejects_bad_evidence() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/vibesdd-evals");
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    for file in ["manifest.toml", "check.py"] {
        fs::copy(source.join(file), root.join(file)).unwrap();
    }
    let specimens = Command::new("python3")
        .args(["-IB", "-c", SPECIMENS])
        .arg(root)
        .output()
        .unwrap();
    let detail = String::from_utf8_lossy(&specimens.stderr);
    assert!(specimens.status.success(), "{detail}");
    assert!(detail.contains(r#""B":[false,false,false,false],"C":[true,true,true,true]"#));
    let (stdout, clean_layout) = report(root);
    assert!(!clean_layout.contains("directory set differs"));
    assert_eq!(report(root).0, stdout);
    let extra = root.join("extra");
    fs::create_dir(&extra).unwrap();
    assert!(report(root).1.contains("directory set differs"));
    fs::remove_dir(extra).unwrap();
    let manifest = root.join("manifest.toml");
    let text = fs::read_to_string(&manifest).unwrap();
    let ids: Vec<_> = text
        .lines()
        .filter_map(|line| line.trim().strip_prefix('"')?.strip_suffix("\","))
        .collect();
    let swapped = text
        .replace(ids[0], "TEMP")
        .replace(ids[1], ids[0])
        .replace("TEMP", ids[1]);
    for invalid in [
        swapped,
        text.replace(ids[0], ids[1]),
        text.replace("schema = 1", "schema = true"),
    ] {
        fs::write(&manifest, invalid).unwrap();
        assert!(report(root).1.contains("invalid corpus manifest"));
    }
    fs::write(&manifest, &text).unwrap();
    fs::remove_dir(root.join(ids[11])).unwrap();
    assert!(report(root).1.contains("directory set differs"));
}
