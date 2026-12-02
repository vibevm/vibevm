specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-REBASE");

mod common;

use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Output,
};
use vibe_requirements::change::read_saved_change;
use walkdir::WalkDir;

const ID: &str = "local-demo";
const MEMBER: &str = "members/shop";
const QUESTION: &str = "Must payouts retry?";

// Include empty directories so an otherwise invisible write is caught too.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    WalkDir::new(root)
        .min_depth(1)
        .into_iter()
        .map(|entry| {
            let entry = entry.unwrap();
            let bytes = entry
                .file_type()
                .is_file()
                .then(|| fs::read(entry.path()).unwrap());
            (entry.path().strip_prefix(root).unwrap().to_owned(), bytes)
        })
        .collect()
}

fn stdout(out: Output) -> Vec<u8> {
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-REBASE")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-QUESTIONS")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-LOCAL-ORIGINS")]
fn foundation_local_origin_commands() {
    let user = common::UserScratch::new();
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let member = root.join(MEMBER);
    fs::create_dir_all(&member).unwrap();
    fs::write(root.join("vibe.toml"), "[project]\ngroup='org.consumer'\nname='demo'\nversion='1.0.0'\n[workspace]\nmembers=['members/shop']\n").unwrap();
    fs::write(
        member.join("vibe.toml"),
        "[project]\ngroup='org.consumer'\nname='shop'\nversion='1.0.0'\n",
    )
    .unwrap();
    let outside_member = || {
        let mut files = snapshot(root);
        files.retain(|path, _| !path.starts_with(MEMBER));
        files
    };
    let root_before = outside_member();
    let change = |args: &[&str]| {
        let out = user
            .vibe()
            .current_dir(root)
            .arg("change")
            .args(args)
            .args(["--path", MEMBER])
            .output()
            .unwrap();
        assert_eq!(outside_member(), root_before);
        out
    };
    stdout(change(&["new", "--title", "Payments", "--id", ID]));
    let saved = || read_saved_change(&member, MEMBER, None, ID).unwrap();
    assert_eq!(saved().manifest.selected_node(), MEMBER);
    let intent = || saved().identity_analysis().unwrap().intent;
    let initial_intent = intent();
    let before = snapshot(&member);
    for flags in [&[][..], &["--apply"][..]] {
        let mut args = vec!["rebase", ID];
        args.extend_from_slice(flags);
        assert_eq!(
            stdout(change(&args)),
            b"no-origins-to-rebase: This local change has no origin captures to rebase.\n"
        );
        assert_eq!(snapshot(&member), before);
        args.push("--json");
        let report: Value = serde_json::from_slice(&stdout(change(&args))).unwrap();
        assert_eq!(
            report,
            json!({"change_id": ID, "applied": false, "origins": [], "diagnostics": [{
                "code": "no-origins-to-rebase", "severity": "info", "message": "This local change has no origin captures to rebase.",
                "file": null, "start_line": null, "end_line": null, "address": null, "fix": null
            }]})
        );
        assert_eq!(snapshot(&member), before);
    }

    let manifest = saved().manifest.directory().join("change.toml");
    let original = fs::read(member.join(&manifest)).unwrap();
    assert_eq!(stdout(change(&["ask", ID, QUESTION])), b"asked q-1\n");
    let updated = fs::read(member.join(&manifest)).unwrap();
    let suffix = updated.strip_prefix(original.as_slice()).unwrap();
    let appended: toml::Table = toml::from_str(std::str::from_utf8(suffix).unwrap()).unwrap();
    assert_eq!(appended.len(), 1);
    let metadata = appended["metadata"].as_table().unwrap();
    assert_eq!(metadata.len(), 1);
    let questions = metadata["questions"].as_array().unwrap();
    assert_eq!(questions.len(), 1);
    let row = questions[0].as_table().unwrap();
    assert_eq!(row["id"].as_str(), Some("q-1"));
    assert_eq!(row["text"].as_str(), Some(QUESTION));
    assert!(row["asked_at"].is_str());
    assert_eq!(row.len(), 3, "an unbound question has no origin fields");
    let mut asked = before;
    asked.insert(manifest, Some(updated));
    assert_eq!(snapshot(&member), asked);
    assert_eq!(intent(), initial_intent);

    let refused = change(&[
        "ask",
        ID,
        "Which origin?",
        "--about",
        "spec://org.example/payments/FEAT-004#DELIVERY",
    ]);
    assert_eq!(refused.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&refused.stderr)
            .contains("--about must be one of this change's origin document addresses")
    );
    assert_eq!(snapshot(&member), asked);
    let listed: Value =
        serde_json::from_slice(&stdout(change(&["questions", ID, "--json"]))).unwrap();
    assert_eq!(
        listed,
        json!({"change_id": ID, "questions": [{"id": "q-1", "text": QUESTION, "about": null, "state": "open", "answer": null}]})
    );
    assert_eq!(snapshot(&member), asked);
    stdout(change(&["answer", ID, "q-1", "Retry failed payouts."]));
    assert_ne!(intent(), initial_intent);
}
