specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-092#TRIALS-SUITE");

use super::{
    coordination, first, lesson,
    support::{ID, init_flow, isolated, report, run},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use vibe_test_support::UserScratch;

const SPECS: &str = "vibevm/vibespecs";
const LIMIT: &str = "spec://org.demo/eval/D#Limit";
const PEER: &str = "spec://org.demo/eval/D#Peer";
const OLD: &str = "spec://org.demo/eval/D#Old";
const NEW: &str = "spec://org.demo/eval/D#New";

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-092#TRIALS-LIST")]
fn trial_07_to_10_complete_real_binary_suite() {
    for (number, trial) in [
        first::trial_01_offline_first_pin as fn(),
        first::trial_02_pinned_lifecycle,
        first::trial_03_four_state_denominators,
        coordination::trial_04_merge_replay,
        coordination::trial_05_reconcile_all_stale_pins,
        coordination::trial_06_authored_question_parity,
        trial_07_inspectors,
        trial_08_markdown_fold,
        trial_09_brownfield,
        trial_10_executable_first_hour,
    ]
    .into_iter()
    .enumerate()
    {
        eprintln!("running trial {:02}", number + 1);
        trial();
    }
}

fn document(sections: &str) -> String {
    format!(
        r#"<spec xmlns="https://vibevm.org/spec/1"><title id="root">Domain</title>{sections}</spec>"#
    )
}
fn write(root: &Path, path: &str, data: impl AsRef<[u8]>) {
    let target = root.join(path);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(target, data).unwrap();
}
fn text(path: impl AsRef<Path>) -> String {
    fs::read_to_string(path).unwrap()
}
fn successor(uri: &str) -> String {
    format!(
        r#"<New title="New"><p>One orchard receipt.</p></New><Old title="Old"><status stage="spec" state="void" ref="{uri}"/></Old>"#
    )
}
fn trial_07_inspectors() {
    let tmp = tempfile::tempdir().unwrap();
    let u = UserScratch::new();
    let root = init_flow(&u, tmp.path());
    let doc = "spec://local.myproj/myproj/D";
    write(
        &root,
        "vibevm/vibespecs/D.xml",
        document(&successor(&format!("{doc}#New"))),
    );
    run(&u, &root, &["spec", "fmt", "D.xml"], 0);
    let found = report(&u, &root, &["where", "orchard receipt"], 0);
    assert_eq!(found["state"], "unique");
    assert_eq!(found["hits"].as_array().unwrap().len(), 1);
    let hit = &found["hits"][0];
    assert_eq!(hit["spec_uri"], format!("{doc}#New"));
    assert_eq!(hit["layer"], "project");
    assert_eq!(
        Path::new(hit["editable_source_path"].as_str().unwrap())
            .canonicalize()
            .unwrap(),
        root.join("vibevm/vibespecs/D.xml").canonicalize().unwrap()
    );
    let tree = report(&u, &root, &["tree", "--schema-version", "2"], 0);
    let boot = &tree["boot"];
    let lane = &boot["static_md"];
    let row = lane["contributions"].as_array().unwrap().first().unwrap();
    let source = text(root.join(lane["path"].as_str().unwrap()));
    let marker = format!(
        "<!-- vibe:static {} — {} -->",
        row["origin"].as_str().unwrap(),
        row["source_path"].as_str().unwrap()
    );
    let (_, body) = source
        .split_once(&marker)
        .unwrap()
        .1
        .split_once('\n')
        .unwrap();
    let body = body.split("<!-- vibe:static ").next().unwrap();
    assert!(!body.is_empty());
    let hash = format!("{:x}", Sha256::digest(body.as_bytes()));
    assert_eq!(row["content_sha256"], hash);
    assert_eq!(row["hash12"], hash[..12]);
    assert!(boot["renamed_anchors"].as_array().unwrap().contains(
        &json!({"old_uri":format!("{doc}#Old"),"heir_uri":format!("{doc}#New"),"document":doc})
    ));
    let help = |args: &[&str]| String::from_utf8(run(&u, &root, args, 0)).unwrap();
    let root_help = help(&["--help"]);
    let questions: Vec<_> = root_help
        .lines()
        .filter(|l| l.contains("?  vibe "))
        .collect();
    assert_eq!(questions.len(), 6);
    assert!(questions.contains(&"What would this change do?  vibe change review <id>"));
    let has_review = |s: &str| {
        s.lines()
            .any(|l| l.split_whitespace().next() == Some("review"))
    };
    assert!(!has_review(&root_help));
    assert!(has_review(&help(&["change", "--help"])));
    let old = tmp.path().join("v1.0.0");
    let new = tmp.path().join("v1.0.1");
    for (dir, version, sections) in [
        (
            &old,
            "1.0.0",
            r#"<Lost title="Lost"/><Old title="Old"/><New title="New"/>"#.to_owned(),
        ),
        (&new, "1.0.1", successor(NEW)),
    ] {
        write(
            dir,
            "vibe.toml",
            format!("[package]\ngroup='org.demo'\nname='eval'\nkind='flow'\nversion='{version}'\n"),
        );
        write(dir, "vibevm/vibespecs/D.xml", document(&sections));
    }
    let (candidate, baseline) = (new.to_str().unwrap(), old.to_str().unwrap());
    let compare = [
        "registry",
        "check-compat",
        "--path",
        candidate,
        "--against",
        baseline,
    ];
    let compat = report(&u, &new, &compare, 1);
    assert_eq!(compat["protocol"], "vibe-anchor-compat/1");
    assert_eq!(compat["candidate"], "org.demo/eval@1.0.1");
    assert_eq!(compat["baseline"], "org.demo/eval@1.0.0");
    assert!(compat["anchors"].as_array().unwrap().contains(&json!({"anchor":"spec://org.demo/eval/D#Lost","classification":"removed-without-tombstone"})));
    write(
        &new,
        "specmap.toml",
        "namespace='org.demo/eval'\nscan_roots=['crates/*']\nspec_roots=['vibevm/vibespecs']\n",
    );
    write(
        &new,
        "crates/x/src/lib.rs",
        format!("#[spec(implements = \"{OLD}\")]\npub fn legacy() {{}}\n"),
    );
    run(&u, &new, &["install", "--offline"], 0);
    let path = new.join("package.specmap.json");
    assert!(!path.try_exists().unwrap());
    run(&u, &new, &["specmap", "--path", new.to_str().unwrap()], 0);
    let map: Value = serde_json::from_str(&text(path)).unwrap();
    assert!(
        map["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["code"] == "code-edge-to-tombstone"
                && w["edge_context"] == json!({"symbol":"x::legacy","uri":OLD,"heir":NEW}))
    );
    let edges: Vec<_> = map["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["from_symbol"] == "x::legacy")
        .map(|e| &e["uri"])
        .collect();
    assert_eq!(edges, [&json!(OLD)]);
}

const MD: &str = "# Domain {#root}\n\n## Limit {#Limit kind=req key=\"Limit\" label=\"domain:cash\"}\n@status:spec/done\n@relates:references spec://org.demo/eval/D#Peer\n\nMaximum is ten.\n\n## Peer {#Peer}\n\nA live peer.\n";
const SECTIONS: &str = r#"<Limit title="Limit" key="Limit" kind="req" label="domain:cash"><status stage="spec" state="done"/><relates verb="references" ref="spec://org.demo/eval/D#Peer"/><p>Maximum is ten.</p></Limit><Peer title="Peer"><p>A live peer.</p></Peer>"#;
fn checked_digest(path: &Path, body: &str) -> String {
    let bytes = text(path);
    let doc = if path.extension().unwrap() == "xml" {
        vibe_specdoc::from_xml(&bytes)
    } else {
        vibe_specdoc::from_markdown(&bytes)
    }
    .unwrap();
    let title = doc.title.unwrap();
    assert_eq!(
        (title.id.as_deref(), title.text.as_str()),
        (Some("root"), "Domain")
    );
    let [limit, peer] = doc.sections.as_slice() else {
        panic!("expected Limit and Peer")
    };
    for (s, id, words) in [(limit, "Limit", body), (peer, "Peer", "A live peer.")] {
        assert_eq!((s.id.as_deref(), s.title.as_str()), (Some(id), id));
        assert_eq!(s.blocks.len(), 1);
        assert!(
            matches!(&s.blocks[0].block,vibe_specdoc::doc::Block::Paragraph(p) if p.text==words)
        );
    }
    assert_eq!(limit.kind.unwrap().as_str(), "req");
    assert_eq!(limit.key.as_deref(), Some("Limit"));
    assert_eq!(limit.label, ["domain:cash"]);
    let status = limit.status.as_ref().unwrap();
    assert_eq!(
        (status.stage.as_str(), status.state.as_str()),
        ("spec", "done")
    );
    let relations: Vec<_> = limit
        .relations
        .iter()
        .map(|r| (r.verb.as_str(), r.target.as_str()))
        .collect();
    assert_eq!(relations, [("references", PEER)]);
    vibe_specdoc::unit_digest(limit)
}
fn open_change(u: &UserScratch, root: &Path, title: &str) -> PathBuf {
    run(u, root, &["change", "new", "--title", title, "--id", ID], 0);
    let dir = root.join(SPECS).join("changes").join(ID);
    write(&dir, "intent.md", format!("# Intent\n{title}.\n"));
    write(
        &dir,
        "acceptance.md",
        format!("# Acceptance\nVerify: {title}.\n"),
    );
    dir
}
fn trial_08_markdown_fold() {
    let fold = |file: &str, source: String, other: &str| {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let u = UserScratch::new();
        write(
            root,
            "vibe.toml",
            "[project]\ngroup='org.demo'\nname='eval'\nversion='1.0.0'\n",
        );
        let specs = root.join(SPECS);
        write(&specs, file, source);
        run(&u, root, &["install", "--offline"], 0);
        run(&u, root, &["spec", "fmt", file], 0);
        let path = specs.join(file);
        let before = checked_digest(&path, "Maximum is ten.");
        for (cmd, field) in [("units", "units"), ("requirements", "rows")] {
            let query = report(&u, root, &[cmd, "--address-prefix", LIMIT], 0);
            assert_eq!(query["truncated"], false);
            let [row] = query[field].as_array().unwrap().as_slice() else {
                panic!("expected one Limit: {query}")
            };
            assert_eq!(row["address"], LIMIT);
            if cmd == "units" {
                for (field, val) in [("kind", "req"), ("key", "Limit"), ("label", "domain:cash")] {
                    assert_eq!(row[field], val);
                }
            } else {
                assert_eq!(row["authoring"]["presence"], "marked");
                assert_eq!(
                    row["authoring"]["status"],
                    json!({"stage":"spec","state":"done"})
                );
            }
        }
        run(&u, root, &["check"], 0);
        let dir = open_change(&u, root, "Reduce the cash limit");
        let retext = ["change", "op", "retext", "--change", ID, "--target", LIMIT];
        let body = ["--body", "Maximum is nine.", "--pin"];
        run(&u, root, &[&retext[..], &body].concat(), 0);
        let delta: toml::Value = toml::from_str(&text(dir.join("delta.toml"))).unwrap();
        let op = &delta["operation"][0];
        assert_eq!(op["base"].as_str(), Some(before.as_str()));
        assert_eq!(
            report(&u, root, &["change", "review", ID], 0)["writable_preview"],
            "checked-ok"
        );
        assert_eq!(
            report(&u, root, &["change", "apply", ID], 0)["outcome"],
            "applied"
        );
        assert!(!specs.join(other).try_exists().unwrap());
        let after = checked_digest(&path, "Maximum is nine.");
        assert_ne!(before, after);
        (before, after)
    };
    assert_eq!(
        fold("D.md", MD.into(), "D.xml"),
        fold("D.xml", document(SECTIONS), "D.md")
    );
}

fn promotion_guard(skill: &str, track: &str) -> bool {
    skill.contains("suspected bugs as observations only. Do not write baseline norms or mark an observed bug impl/done.") && skill.contains("Ask the domain owner which observations become contract. Record the selection in the change. Create a separate domain document with `vibe spec new` and author each selected fact with `vibe change op add --pin`, then review and fold. With no selection record `no norm yet`, close the observation change and leave the baseline untouched. Do not auto-promote.") && track.contains("Only a recorded domain-owner selection authorizes a fact; a refusal or no selection records no norm yet. For selected behavior create a title-only domain document and add the norm by pinned operation; never copy observed code into a baseline as impl/done.")
}
fn baseline(specs: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let changes = specs.join("changes");
    walkdir::WalkDir::new(specs)
        .into_iter()
        .filter_entry(|e| e.path() != changes)
        .map(Result::unwrap)
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            (
                e.path().strip_prefix(specs).unwrap().to_owned(),
                fs::read(e.path()).unwrap(),
            )
        })
        .collect()
}
fn trial_09_brownfield() {
    let tmp = tempfile::tempdir().unwrap();
    let u = UserScratch::new();
    let root = init_flow(&u, tmp.path());
    let specs = root.join(SPECS);
    for (suffix, reference) in [
        ("change", "start.md"),
        ("build", "evidence.md"),
        ("review-fold", "reconcile.md"),
        ("inspect", "report.md"),
        ("adopt", "track-l.md"),
    ] {
        let name = format!("vibesdd-{suffix}");
        let r = report(
            &u,
            &root,
            &[
                "skill", "install", "--agent", "claude", "--scope", "project", "--skill", &name,
                "--yes",
            ],
            0,
        );
        assert_eq!(r["results"][0]["skill"], name);
        assert_eq!(r["unresolved_references"], json!([]));
        let dir = root.join(".claude/skills").join(name);
        let skill = text(dir.join("SKILL.md"));
        let reference = format!("references/{reference}");
        assert_eq!(skill.matches("](").count(), 1);
        assert!(skill.contains(&format!("]({reference})")));
        let recipe = text(dir.join(reference));
        if suffix == "adopt" {
            assert!(promotion_guard(&skill, &recipe));
            assert!(!promotion_guard(
                &skill.replace(
                    "With no selection record `no norm yet`",
                    "With no selection promote the observation"
                ),
                &recipe
            ));
            assert!(!promotion_guard(
                &skill,
                &recipe.replace("Only a recorded domain-owner selection", "Any observation")
            ));
        }
    }
    write(
        &specs,
        "Existing.xml",
        document(
            r#"<Existing title="Existing" kind="req"><status stage="spec" state="done"/><p>Keep existing receipts.</p></Existing>"#,
        ),
    );
    let requirements = || {
        let query = report(
            &u,
            &root,
            &[
                "requirements",
                "--address-prefix",
                "spec://local.myproj/myproj/",
            ],
            0,
        );
        assert_eq!(query["truncated"], false);
        query["rows"].as_array().unwrap().clone()
    };
    let before = baseline(&specs);
    let rows = requirements();
    assert!(
        rows.iter()
            .any(|r| r["address"] == "spec://local.myproj/myproj/Existing#Existing")
    );
    write(
        &root,
        "legacy.py",
        "import unittest\n\ndef refund(n):\n    return n + 1\n\nclass RefundTest(unittest.TestCase):\n    def test_refund(self):\n        n = 10\n        value = refund(n)\n        self.assertEqual(value, 11)\n        print(f'refund({n})={value}')\n\nunittest.main()\n",
    );
    let python = if cfg!(windows) { "python" } else { "python3" };
    let result = isolated(&u, assert_cmd::Command::new(python))
        .current_dir(&root)
        .args(["-I", "legacy.py"])
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    let log = String::from_utf8(result.stderr).unwrap();
    assert!(log.lines().any(|l| l.starts_with("Ran 1 test in ")) && log.lines().any(|l| l == "OK"));
    let output = String::from_utf8(result.stdout).unwrap();
    let observation = output.trim();
    assert_eq!(observation, "refund(10)=11");
    let owner_selection: Option<&str> = None;
    let decision = match owner_selection {
        None => "no norm yet",
        Some(_) => panic!("expected observation-only closure"),
    };
    let dir = open_change(&u, &root, "Characterize the legacy refund");
    let work = format!(
        "schema=1\n[[items]]\nid='work-observe'\n# Observed in legacy.py: {observation}\n# Owner selection: {decision}\n"
    );
    write(&dir, "work.toml", &work);
    fs::OpenOptions::new()
        .append(true)
        .open(dir.join("change.toml"))
        .unwrap()
        .write_all(b"\n[[documents]]\nrole='work'\npath='work.toml'\nnormative=false\ninput=true\n")
        .unwrap();
    run(&u, &root, &["change", "check", ID], 0);
    assert_eq!(
        report(&u, &root, &["change", "close", ID], 0)["outcome"],
        "closed"
    );
    let closure =
        vibe_core::manifest::change::ClosureRecord::parse_str(&text(dir.join("closure.toml")))
            .unwrap();
    assert_eq!(closure.change, ID);
    assert!(closure.operations.is_empty());
    assert!(!dir.join("delta.toml").try_exists().unwrap());
    assert_eq!(text(dir.join("work.toml")), work);
    let remaining = requirements();
    assert_eq!(remaining, rows);
    assert!(
        remaining
            .iter()
            .all(|r| r["authoring"]["status"] != json!({"stage":"impl","state":"done"}))
    );
    assert_eq!(baseline(&specs), before);
}
fn trial_10_executable_first_hour() {
    lesson::check_first_hour();
}
