//! A real local frontier, detached approvals and native writes in a disposable checkout.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-BEHAVIORAL-WITNESS-AND-FOLD");
mod common;
use ring::signature::{Ed25519KeyPair, KeyPair};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    process::Command,
};
use vibe_requirements::change::*;
use vibe_workflow::{
    decision::EffectManifest,
    model::{ApprovalProvenance, ControlLevel, GateClass},
    state::sha256,
    tracks::deslop::{fold, witness::*},
};
const DOC: &str = "vibevm/vibespecs/common/RULE.xml";
const ID: &str = "chg-0123456789abcdef0123456789abcdef";
const MEMBER: &str = "spec://org.fixture/demo/common/RULE#Old";
fn put(root: &Path, path: &str, data: impl AsRef<[u8]>) {
    let f = root.join(path);
    fs::create_dir_all(f.parent().unwrap()).unwrap();
    fs::write(f, data).unwrap();
}
fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn wire(v: &Value) -> Vec<u8> {
    let mut sorted = v.clone();
    sorted.sort_all_objects();
    serde_json::to_vec(&sorted).unwrap()
}
fn sign(k: &Ed25519KeyPair, v: &Value) -> String {
    hex(k.sign(&wire(v)).as_ref())
}
fn check(level: &str) {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let root = tmp.path().join("consumer");
    let owner = Ed25519KeyPair::from_seed_unchecked(&[28; 32]).unwrap();
    let author = Ed25519KeyPair::from_seed_unchecked(&[29; 32]).unwrap();
    put(
        &home,
        ".vibe/trust/workflow-signers.toml",
        format!(
            "schema=1\n[[signers]]\nid='owner'\npublic_key_hex='{}'\n[[signers]]\nid='author'\npublic_key_hex='{}'",
            hex(owner.public_key().as_ref()),
            hex(author.public_key().as_ref())
        ),
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for (p, m) in [
            ("", 0o700),
            (".vibe", 0o700),
            (".vibe/trust", 0o700),
            (".vibe/trust/workflow-signers.toml", 0o600),
        ] {
            fs::set_permissions(home.join(p), fs::Permissions::from_mode(m)).unwrap();
        }
    }
    put(
        &root,
        "vibe.toml",
        "[project]\ngroup='org.fixture'\nname='demo'\nversion='1.0.0'\n",
    );
    put(&root, ".gitignore", ".vibe/\n");
    put(
        &root,
        "vibevm/workflow.toml",
        format!("schema=1\ncontrol_level='{level}'\n"),
    );
    let cli = |args: &[&str], ok: bool| {
        let o = Command::new(env!("CARGO_BIN_EXE_vibe"))
            .current_dir(&root)
            .env("HOME", &home)
            .env("VIBE_SETTINGS", home.join(".vibe"))
            .arg("--json")
            .args(args)
            .output()
            .unwrap();
        assert_eq!(o.status.success(), ok, "{args:?} {o:?}");
        serde_json::from_slice::<Value>(&o.stdout).unwrap()
    };
    let xml=vibe_specdoc::from_xml(r#"<spec xmlns="https://vibevm.org/spec/1"><Old title="Old" kind="req"/><Keep title="Keep" kind="req"><p><A fact="true" status="impl/done" requires="implementation,verification">Keep equality.</A></p></Keep></spec>"#).unwrap();
    let before = vibe_specdoc::to_xml(&xml);
    put(&root, DOC, &before);
    cli(
        &["change", "new", "--title", "Retire obsolete", "--id", ID],
        true,
    );
    put(
        &root,
        &format!("vibevm/vibespecs/changes/{ID}/delta.toml"),
        format!(
            "schema=1\n[[operation]]\nid='op-1'\nclass='remove'\ntarget='{MEMBER}'\nbase='{}'\nreason='Obsolete'\n",
            vibe_specdoc::unit_digest(&xml.sections[0])
        ),
    );
    let src = "pub fn expired(now:i32,deadline:i32)->bool { now >= deadline }\n#[cfg(test)] #[path=\"src/checks.rs\"] mod checks;\n";
    let test = "use super::expired;\n#[test] fn boundary(){assert!(expired(7,7), \"deadline equality\");}\n";
    put(&root, "src/lib.rs", src);
    put(&root, "src/checks.rs", test);
    put(&root, "src/old.rs", "// obsolete\n");
    let ws = vibe_workspace::Workspace::discover(&root).unwrap();
    vibe_workspace::specmap_authority::publish(
        &ws,
        &root,
        &[(".".into(), Default::default())].into(),
    )
    .unwrap();
    let git = |args: &[&str]| common::org_host::git(&root, args);
    git(&["init", "-q"]);
    git(&["add", "."]);
    git(&["commit", "-qm", "Baseline"]);
    let base = git(&["rev-parse", "HEAD"]);
    let mut v = cli(
        &[
            "workflow",
            "start",
            "--track",
            "deslop",
            "--creation-key",
            "release",
        ],
        true,
    );
    let session = v["session_id"].as_str().unwrap().to_string();
    let path = root.join(format!(".vibe/workflows/{session}"));
    let mat = path.join("materials");
    let rel = path.join("release");
    let p = vibe_safefs::Project::open(&root).unwrap();
    let ident = p.identity_token().unwrap();
    let ws = vibe_workspace::Workspace::discover_selected(&root).unwrap();
    let model = read_change_model(&ws, ID).unwrap();
    let docs = read_documents(&ws, &model).unwrap();
    let plan = plan_fold(&model, &docs, false);
    let after = vibe_specdoc::to_xml(&plan.documents["common/RULE"]);
    let blob = |s: &str| {
        let h = sha256(s.as_bytes());
        put(&mat, &h, s);
        json!({"path":format!("materials/{h}"),"sha256":h})
    };
    let fold =
        json!({"change":ID,"files":[{"path":DOC,"before":blob(&before),"after":blob(&after)}]});
    let cleanup = json!([{"path":"src/old.rs","before":blob("// obsolete\n"),"after":null}]);
    let sources: BTreeSet<_> = [DOC, "src/lib.rs", "src/checks.rs", "src/old.rs"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let inventory = || fold::local_inventory(&p, &docs, "org.fixture/demo", &sources).unwrap();
    let old = inventory();
    put(&root, DOC, &after);
    let folded = inventory();
    let indices = serde_json::to_vec(&[&old, &folded, &folded]).unwrap();
    put(&root, DOC, &before);
    let binding = json!({"project":ident,"base":base,"step":"deslop-semantic","cohort":sha256(&indices),"fold":fold,"cleanup":cleanup});
    let cap = json!({"retired":"Obsolete"});
    let ordered_sign =
        |k: &Ed25519KeyPair, v: &Value| hex(k.sign(&serde_json::to_vec(v).unwrap()).as_ref());
    let signature = ordered_sign(
        &owner,
        &json!([
            "vibe-deslop-observations/1",
            binding,
            [MEMBER, "dse", "retire-zombie"],
            [null, null, "Obsolete"],
            cap
        ]),
    );
    let obs = blob(&json!({"capture":cap,"signature":signature}).to_string())["sha256"].clone();
    let mut candidate = json!({"schema":1,"step_id":"deslop-semantic","base_revision":base,"domain":"Retire obsolete","write_area":[DOC,"src/old.rs"],"members":[{"id":MEMBER,"pass":"dse","disposition":"retire-zombie","retirement_reason":"Obsolete","witness":obs,"evidence":[obs]}],"fold":fold,"cleanup":cleanup});
    candidate["author_attestation"] = json!({"signer_id":"author","signature_hex":ordered_sign(&author,&json!(["deslop-author-v1",ident,session,candidate]))});
    let raw = serde_json::to_vec(&candidate).unwrap();
    put(&mat, "candidate.json", &raw);
    let ackfile = home.join("ack");
    put(
        &home,
        "ack",
        r#"{"schema":1,"kind":"deslop-candidate","material":"materials/candidate.json"}"#,
    );
    let ack = |v: &Value, ok| {
        cli(
            &[
                "workflow",
                "next",
                "--session",
                &session,
                "--ack",
                v["step_id"].as_str().unwrap(),
                "--issued-generation",
                &v["generation"].to_string(),
                "--evidence",
                ackfile.to_str().unwrap(),
            ],
            ok,
        )
    };
    v = ack(&v, true);
    assert_eq!(v["step_id"], "classify-cohort", "{v}");
    let prefix = "evidence/deslop";
    let art = |n: &str, b: &[u8]| json!({"path":n,"sha256":sha256(b)});
    let generation = path.join(format!("generations/{}/{prefix}", v["generation"]));
    let diff = |name: &str| {
        let n = format!("{name}.diff");
        let b = fs::read(generation.join(&n)).unwrap();
        put(&rel, &n, &b);
        art(&format!("{prefix}/{n}"), &b)
    };
    let diffs = json!({"fold":diff("fold"),"cleanup":diff("cleanup")});
    assert_eq!(ack(&v, false)["code"], "WF-BEHAVIORAL-WITNESS-MISSING");
    let store_dir = tmp.path().join("witness");
    fs::create_dir(&store_dir).unwrap();
    let store = vibe_safefs::Project::open(&store_dir).unwrap();
    let images: BTreeMap<_, _> = [("lib.rs", src), ("src/checks.rs", test)]
        .into_iter()
        .map(|(n, s)| {
            let h = sha256(s.as_bytes());
            put(&store_dir, &format!("blobs/{h}"), s);
            (n.to_owned(), h)
        })
        .collect();
    let installed = Command::new("rustc")
        .args(["--print", "sysroot"])
        .output()
        .unwrap();
    let sys = std::str::from_utf8(&installed.stdout).unwrap().trim();
    let selected = WitnessSelection {
        test: "checks::boundary".into(),
        test_file: "src/checks.rs".into(),
        test_sha256: sha256(test.as_bytes()),
        input_expression: "expired(7,7)".into(),
        expected_message: "deadline equality".into(),
    };
    let capture = check_witness(
        &LocalRunContext {
            consumer: &p,
            store: &store,
            rust_sysroot: Path::new(sys),
            approved: &selected,
        },
        &HeldDeslopEffect {
            consumer: &p,
            store: &store,
            candidate: &raw,
            intended: &images,
            after_cleanup: &images,
        },
        &Obligation {
            id: MEMBER,
            source: "lib.rs",
            original: "now >= deadline",
            replacement: "now > deadline",
            predecessor: None,
        },
        &selected,
    )
    .unwrap();
    let persist = |role: &str, file: &str, b: &[u8]| {
        put(&rel, file, b);
        art(&format!("{prefix}/release/{role}"), b)
    };
    let witness = persist("witness-0", "run", &serde_json::to_vec(&capture).unwrap());
    let mut evidence = vec![];
    use vibe_workflow::tracks::deslop::skeptic::*;
    let author_key = hex(author.public_key().as_ref());
    let candidate_hash = sha256(&raw);
    let frame = |domain: &str, fields: &[&str]| {
        let mut data = domain.as_bytes().to_vec();
        for s in fields {
            data.extend_from_slice(&(s.len() as u64).to_be_bytes());
            data.extend_from_slice(s.as_bytes());
        }
        hex(owner.sign(&data).as_ref())
    };
    let author_capture = frame(
        "vibe-author-capture/1",
        &[
            &ident,
            &base,
            &candidate_hash,
            "author",
            "creation",
            &author_key,
        ],
    );
    let probe = Probe {
        name: &selected.test,
        command: "rustc --test lib.rs; probe checks::boundary --exact",
        finding: "deadline equality",
        input: "7,7",
        guard: "src/checks.rs",
        guard_sha256: &selected.test_sha256,
        intended: "pass",
        counterexample: "failed: deadline equality",
        final_result: "pass",
        verifier_signature: "",
    };
    let held = HeldEffect {
        project: &ident,
        base: &base,
        step: "deslop-apply",
        candidate: &raw,
        intent: "Retire obsolete",
        members: [(
            MEMBER,
            vibe_workflow::model::CandidateDisposition::RetireZombie,
        )]
        .into(),
        write_area: &[DOC, "src/old.rs"],
        fold_diff: &fs::read_to_string(rel.join("fold.diff")).unwrap(),
        cleanup_diff: &fs::read_to_string(rel.join("cleanup.diff")).unwrap(),
        files: [
            (
                DOC,
                Images {
                    before: Some(&before),
                    folded: Some(&after),
                    after: Some(&after),
                    protected: true,
                },
            ),
            (
                "src/old.rs",
                Images {
                    before: Some("// obsolete\n"),
                    folded: Some("// obsolete\n"),
                    after: None,
                    protected: true,
                },
            ),
            (
                "src/checks.rs",
                Images {
                    before: Some(test),
                    folded: Some(test),
                    after: Some(test),
                    protected: true,
                },
            ),
        ]
        .into(),
        callers: &[],
        local_edges: &[],
        unknown_consumers: &["unknown"],
        probes: std::slice::from_ref(&probe),
        author: Author {
            principal: "author",
            session: "creation",
            public_key_hex: &author_key,
            owner_signature: &author_capture,
        },
    };
    let packet = held.packet().unwrap();
    let observation = frame(
        "vibe-checked-witness/1",
        &[
            &ident,
            &base,
            "deslop-apply",
            &candidate_hash,
            &sha256(&packet),
            &sha256(&wire(&json!(probe))),
        ],
    );
    evidence.push(persist("skeptic-packet", "packet", &packet));
    let mut response = json!({"reviewer":{"kind":"owner"},"principal":"owner","session":"review-session","finding":"deadline equality","distinguishing_input":"7,7","surviving_guard":"src/checks.rs","disposition":"guarded","signature":""});
    let r: Review = serde_json::from_value(response.clone()).unwrap();
    response["signature"] = hex(owner.sign(&r.signing_bytes(&held, &packet)).as_ref()).into();
    let review = wire(&response);
    evidence.push(persist("skeptic-response", "review", &review));
    let files = [
        "capture-receipt.json",
        "scope.txt",
        "questions.json",
        "key.json",
        "baseline.txt",
        "baseline.envelope.json",
        "baseline-response.json",
        "corrected.txt",
        "corrected.envelope.json",
        "corrected-response.json",
    ];
    for (role, file) in [
        "ledger",
        "scope",
        "questions",
        "key",
        "before-corpus",
        "before-envelope",
        "before-answers",
        "after-corpus",
        "after-envelope",
        "after-answers",
    ]
    .into_iter()
    .zip(files)
    {
        let data = fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../vibe-workflow/tests/data/deslop-readers")
                .join(file),
        )
        .unwrap();
        evidence.push(persist(role, file, &data));
    }
    let m:EffectManifest=serde_json::from_value(json!({"schema":1,"action":"destructive-delete","selection":ID,"gate_reason":"Retire obsolete","project":"org.fixture/demo","destination":"private","session_id":session,"step_id":"deslop-apply","base_revision":base,"candidate_sha256":[sha256(&raw)],"fold":[{"path":DOC,"before":sha256(before.as_bytes()),"after":sha256(after.as_bytes())}],"cleanup":[{"path":"src/old.rs","before":sha256(b"// obsolete\n"),"after":null}],"deslop_diffs":diffs,"tests":[art("src/checks.rs",test.as_bytes())],"witnesses":[witness],"skeptic":evidence})).unwrap();
    let mut cert = json!({"tests":["src/checks.rs"],"witnesses":{(MEMBER):"run"},"packet":"packet","review":"review","author":"author","author_session":"creation","author_key":author_key,"author_capture":author_capture,"observation":observation,"reviewer":"owner","reviewer_session":"review-session","reader":files});
    cert["signature"] = sign(
        &owner,
        &json!([
            "vibe-deslop-verified-captures/1",
            ident,
            m.digest().unwrap(),
            cert
        ]),
    )
    .into();
    put(&rel, "capture.json", wire(&cert));
    fs::remove_file(rel.join("review")).unwrap();
    assert_eq!(ack(&v, false)["code"], "WF-SKEPTIC-REQUIRED");
    put(&rel, "review", &review);
    v = ack(&v, true);
    assert_eq!(v["step_id"], "deslop-apply");
    if level != "yolo" {
        assert_eq!(v["outcome"], "awaiting-owner");
        let d = v["effect_manifest_sha256"].as_str().unwrap();
        let manifest: EffectManifest = serde_json::from_slice(
            &fs::read(path.join(format!(
                "generations/{}/effects/{d}/effect_manifest.json",
                v["generation"]
            )))
            .unwrap(),
        )
        .unwrap();
        let mode: ControlLevel = serde_json::from_value(json!(level)).unwrap();
        let msg = vibe_workflow::trust::decision_bytes(
            &manifest,
            &base,
            mode,
            GateClass::Architectural,
            ApprovalProvenance::HumanConfirmed,
        )
        .unwrap();
        let file = home.join("proof.json");
        put(
            &home,
            "proof.json",
            wire(&json!({"signer_id":"owner","signature_hex":hex(owner.sign(&msg).as_ref())})),
        );
        v = cli(
            &[
                "workflow",
                "decide",
                "--session",
                &session,
                "--step",
                "deslop-apply",
                "--issued-generation",
                &v["generation"].to_string(),
                "--actor",
                "human",
                "--confirm-digest",
                d,
                "--proof",
                file.to_str().unwrap(),
            ],
            true,
        );
    }
    for (dir, file) in [
        (&rel, "fold.diff"),
        (&rel, "cleanup.diff"),
        (&root, "src/checks.rs"),
    ] {
        let bytes = fs::read(dir.join(file)).unwrap();
        put(dir, file, "changed");
        assert_eq!(ack(&v, false)["code"], "WF-STALE-APPROVAL");
        assert_eq!(fs::read_to_string(root.join(DOC)).unwrap(), before);
        assert!(root.join("src/old.rs").exists());
        put(dir, file, bytes);
    }
    put(&root, "foreign", "external");
    assert_eq!(ack(&v, false)["code"], "WF-WRITE-AREA-VIOLATION");
    assert_eq!(fs::read(root.join("foreign")).unwrap(), b"external");
    fs::remove_file(root.join("foreign")).unwrap();
    if level == "yolo" {
        cli(&["change", "apply", ID], true);
        assert!(root.join("src/old.rs").exists());
    }
    let done = ack(&v, true);
    assert_eq!(done["outcome"], "completed");
    assert_eq!(ack(&v, true), done);
    assert!(!root.join("src/old.rs").exists());
    assert_eq!(fs::read_to_string(root.join(DOC)).unwrap(), after);
    assert!(after.contains("Keep equality."));
    assert_eq!(git(&["rev-parse", "HEAD"]), base);
}
#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-BEHAVIORAL-WITNESS-AND-FOLD",
    r = 1
)]
fn deslop_managed_apply_rechecks_held_material() {
    for level in ["strict", "yolo-arch-guard", "yolo"] {
        check(level)
    }
}
