//! Pinned planning observes real bytes; neither replay nor compatibility is approval.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-BEHAVIORAL-WITNESS-AND-FOLD");
mod common;
use serde_json::{Value, json};
use std::process::Command;
use std::{fs, path::Path, process::Output};
use vibe_requirements::change::*;
use vibe_workflow::state::sha256;
const REQ: &str = "implementation,verification";
use vibe_workflow::{model::CandidateDisposition::*, tracks::deslop::fold::*};
const BASE: &str = "spec://org.acme/auth/common/RULE";
const DOC: &str = "vibevm/vibespecs/common/RULE.xml";
const ID: &str = "chg-0123456789abcdef0123456789abcdef";
const ATTR: &str = r#"status="impl/work" requires="implementation,verification" action="continue" actionstage="test" audience="dev" ref="guard""#;
fn put(root: &Path, path: &str, bytes: impl AsRef<[u8]>) {
    let f = root.join(path);
    fs::create_dir_all(f.parent().unwrap()).unwrap();
    fs::write(f, bytes).unwrap();
}
fn cli(root: &Path, line: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vibe"))
        .current_dir(root)
        .env("VIBE_SETTINGS", root.join("settings"))
        .args(line.split_whitespace())
        .output()
        .unwrap()
}
fn ok(out: Output) -> Vec<u8> {
    assert!(out.status.success(), "{out:?}");
    out.stdout
}
fn xml(body: &str) -> String {
    format!(r#"<spec xmlns="https://vibevm.org/spec/1">{body}</spec>"#)
}
fn section(target: &str, sibling: &str, body: &str) -> String {
    format!(
        r#"<Keep title="Keep" kind="req"><p><A fact="true" {target}>{body}</A></p><p><B fact="true" {sibling}>Sibling.</B></p></Keep>"#
    )
}
#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-BEHAVIORAL-WITNESS-AND-FOLD"
)]
fn deslop_fold_inventory_and_offline_compat() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let original = section(ATTR, ATTR, "Old prose.");
    let proposed = original.replace("Old prose.", "New prose.");
    let release = |path, version, body| {
        let dir = root.join(path);
        let manifest = format!(
            "[package]\ngroup=\"org.acme\"\nname=\"auth\"\nkind=\"flow\"\nversion=\"{version}\"\n"
        );
        put(&dir, "vibe.toml", manifest);
        put(&dir, "spec/D.xml", xml(body));
    };
    release("candidate", "1.1.0", "");
    release("prior", "1.0.0", r#"<Plain title="Plain"/>"#);
    let cmd = "registry check-compat --json --path candidate --against";
    let [broken, refused] = ["prior", "missing"].map(|p| cli(root, &format!("{cmd} {p}")));
    let attempt = |o| Comparison::Attempt("org.acme/auth@1.1.0", "org.acme/auth@1.0.0", o);
    let root = &root.join("held");
    let project = "[project]\ngroup=\"org.acme\"\nname=\"auth\"\nversion=\"1.0.0\"\n";
    put(root, "vibe.toml", project);
    let doc = vibe_specdoc::from_xml(&xml(&format!(
        r#"{original}<Dup title="Dup" kind="req"/><Gone title="Gone" kind="req"/>"#
    )))
    .unwrap();
    let original_xml = vibe_specdoc::to_xml(&doc);
    put(root, DOC, &original_xml);
    let rs = "src/lib.rs";
    let edge = format!(
        "specmark::scope!(\"{BASE}#Dup\");\n#[spec(implements=\"{BASE}#Dup\")] pub fn guard() {{}}\npub fn scoped() {{}}\n"
    );
    put(root, rs, &edge);
    ok(cli(root, &format!("change new --title Fold --id {ID}")));
    let dir = root.join(format!("vibevm/vibespecs/changes/{ID}"));
    let mut delta = "schema=1\n".to_string();
    let merge = format!("reason='Duplicate'\nheir='{BASE}#Keep'");
    let ops = [
        ("Keep", "retext", "payload='payload/keep.xml'"),
        ("Dup", "remove", &merge),
        ("Gone", "remove", "reason='Obsolete'"),
    ];
    for (i, (id, class, extra)) in ops.into_iter().enumerate() {
        delta += &format!(
            "[[operation]]\nid='op-{i}'\nclass='{class}'\nbase='{}'\ntarget='{BASE}#{id}'\n{extra}\n",
            vibe_specdoc::unit_digest(&doc.sections[i])
        );
    }
    put(&dir, "delta.toml", delta);
    let payload = "payload/keep.xml";
    put(&dir, payload, xml(&proposed));
    let git = |args: &[&str]| common::org_host::git(root, args);
    let ws = vibe_workspace::Workspace::discover(root).unwrap();
    let nodes = [(".".into(), Default::default())].into();
    vibe_workspace::specmap_authority::publish(&ws, root, &nodes).unwrap();
    git(&["init", "-q"]);
    git(&["add", "."]);
    git(&["commit", "-qm", "Held fixture"]);
    let base = git(&["rev-parse", "HEAD"]);
    let selected = vibe_workspace::Workspace::discover_selected(root).unwrap();
    let address = |id: &str| format!("{BASE}#{id}");
    let choices = Selections::from([
        (address("Dup"), (MergeDuplicate, Some(address("Keep")))),
        (address("Gone"), (RetireZombie, None)),
    ]);
    let check = |body: &str, choices: &Selections| -> Option<FoldEvaluation> {
        put(&dir, payload, xml(body));
        let m = read_change_model(&selected, ID).ok()?;
        let docs = read_documents(&selected, &m).ok()?;
        let plan = plan_fold(&m, &docs, false);
        check_pinned(&m, &docs, &plan, choices, FoldPhase::Staging).ok()?;
        Some(plan)
    };
    for field in ATTR.split_whitespace() {
        let changed = ATTR.replace(field, "");
        for (a, b) in [(&*changed, ATTR), (ATTR, &*changed)] {
            let body = section(a, b, "New prose.");
            assert!(check(&body, &choices).is_none(), "{field}");
        }
    }
    let noncanonical = proposed.replace(REQ, "verification,implementation");
    assert!(check(&noncanonical, &choices).is_none());
    for disposition in [RetireZombie, MergeDuplicate, TautologyDrop, DemoteToDesign] {
        let mut sel = choices.clone();
        let heir = (disposition == MergeDuplicate).then(|| address("B"));
        sel.insert(address("A"), (disposition, heir.clone()));
        if disposition == DemoteToDesign {
            assert!(check(&proposed, &sel).is_none());
            for norm in ["decision", "specification"] {
                let body = section(&ATTR.replace(REQ, norm), ATTR, "Norm.");
                assert!(check(&body, &sel).is_some());
            }
        } else {
            let mut status = "status=\"spec/void\"".to_owned();
            if let Some(h) = heir {
                status += &format!(" ref=\"{h}\"");
            }
            let invalid = section(&format!("{status} requires=\"\""), ATTR, "Retired.");
            assert!(check(&invalid, &sel).is_none());
            assert!(check(&section(&status, ATTR, "Retired."), &sel).is_some());
        }
    }
    let plan = check(&proposed, &choices).unwrap();
    let after = vibe_specdoc::to_xml(&plan.documents["common/RULE"]);
    let heir = format!("ref=\"{BASE}#Keep\"");
    for text in ["New prose.", "Sibling.", "Obsolete", &heir] {
        assert!(after.contains(text));
    }
    let report = |line: &str| serde_json::from_slice::<Value>(&ok(cli(root, line))).unwrap();
    let replay = report(&format!(
        "--json change review {ID} --against {base} --with-coverage"
    ));
    let preflight = report(&format!("--json change apply {ID} --plan-only"));
    for r in [&replay, &preflight] {
        let ops = r["operations"].as_array().unwrap();
        assert_eq!(ops.len(), 3);
        assert!(ops.iter().all(|op| op["outcome"] == "apply"));
    }
    assert_eq!(replay["target_oid"], base.trim());
    for row in replay["coverage"].as_array().unwrap() {
        assert_ne!(row["coverage_state"], "verified-observed");
    }
    let held = vibe_safefs::Project::open(root).unwrap();
    let model = read_change_model(&selected, ID).unwrap();
    let docs = read_documents(&selected, &model).unwrap();
    let sources = [DOC.into(), rs.into()].into();
    let inv = || local_inventory(&held, &docs, model.manifest.coordinate(), &sources).unwrap();
    let incoming = |rows: &std::collections::BTreeMap<String, Value>, id| {
        let edge = json!(["implements", address(id)]);
        rows.values()
            .filter_map(|v| v["edges"].as_array())
            .flatten()
            .filter(|e| **e == edge)
            .count()
    };
    for (input, state) in [
        (attempt(&broken), "completed"),
        (attempt(&refused), "refused"),
        (Comparison::ProjectOnly, "unavailable"),
        (Comparison::FirstRelease, "unavailable"),
    ] {
        let r = comparison(input).unwrap();
        assert_eq!(r["external_consumers"], "unknown");
        assert_eq!(r["outcome"], state);
        if state == "completed" {
            assert_eq!(r["breaking"], true);
            let class = &r["report"]["anchors"][0]["classification"];
            assert_eq!(class, "removed-without-tombstone");
        }
        let rows = inv();
        let status = rows[&address("A")]["raw"]["status"].as_str().unwrap();
        let parsed = vibe_facts::FactStatus::parse(status).unwrap();
        assert_eq!(parsed.to_string(), "impl/work");
        for id in ["A", "B"] {
            assert_eq!(rows[&address(id)]["parent"], "Keep");
        }
        assert_eq!(rows[&address("Keep")]["live"], true);
        assert_eq!(incoming(&rows, "Dup"), 2);
    }
    assert_eq!(fs::read(root.join(DOC)).unwrap(), original_xml.as_bytes());
    assert_eq!(fs::read(root.join(rs)).unwrap(), edge.as_bytes());
    let migrated = edge.replace("#Dup", "#Keep");
    let digest = |p, b: &str, a: &str| sha256(file_diff(p, Some(b), Some(a)).unwrap().as_bytes());
    const FOLD: &str = "79eaeea6b99794374581faa5fdc00a2e0c94edb67b834999f7eb0b6436a5fce6";
    const CLEANUP: &str = "2994e331066979619f10ebb45bdf46561cb8bbacd6490155a0a164025af79e85";
    assert_eq!(digest(DOC, &original_xml, &after), FOLD);
    assert_eq!(digest(rs, &edge, &migrated), CLEANUP);
    check_pinned(&model, &docs, &plan, &choices, FoldPhase::Staging).unwrap();
    apply_fold(&selected, &model, &docs, plan).unwrap();
    assert_eq!(fs::read(root.join(DOC)).unwrap(), after.as_bytes());
    put(root, rs, &migrated);
    assert_eq!(fs::read(root.join(rs)).unwrap(), migrated.as_bytes());
    assert_eq!(incoming(&inv(), "Dup"), 0);
    assert_eq!(incoming(&inv(), "Keep"), 2);
}
