mod change_support;
mod common;

use change_support::{ADDRESS, ChangeWorld, ID};
use std::{fs, process::Output};
use vibe_requirements::change::read_saved_change;

fn assert_success(out: Output) {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-LOCAL-ORIGINS")]
fn foundation_local_scaffold_without_installed_world() {
    let user = common::UserScratch::new();
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let manifest = "[project]\ngroup='org.consumer'\nname='demo'\nversion='1.0.0'\n";
    fs::write(root.join("vibe.toml"), manifest).unwrap();
    assert_success(
        user.vibe()
            .current_dir(root)
            .args(["change", "new", "--title", "EU payouts", "--id", ID])
            .output()
            .unwrap(),
    );
    let dir = root.join(common::spec_rel(&format!("changes/{ID}")));
    let mut names: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    names.sort();
    assert_eq!(names, ["acceptance.md", "change.toml", "intent.md"]);
    assert_eq!(
        fs::read_to_string(dir.join("intent.md")).unwrap(),
        "# EU payouts\n\nDescribe the intended change here.\n"
    );
    let text = fs::read_to_string(dir.join("change.toml")).unwrap();
    assert!(text.contains("# Local changes require vibe >= 1.0.14."));
    let wire: toml::Value = toml::from_str(&text).unwrap();
    assert!(wire["origins"].as_array().unwrap().is_empty());
    assert!(
        read_saved_change(root, ".", None, ID)
            .unwrap()
            .manifest
            .origins()
            .is_empty()
    );
    assert_eq!(
        fs::read_to_string(root.join("vibe.toml")).unwrap(),
        manifest
    );
    assert!(!root.join(vibe_core::manifest::Lockfile::FILENAME).exists());
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-SCAFFOLD")]
fn foundation_local_scaffold_groups_distinct_facts_by_locked_pin() {
    let w = ChangeWorld::installed();
    let billing = w.registry.path().join("org.example/billing/v1.0.0");
    common::copy_tree(
        &w.registry.path().join("org.example/payments/v1.0.0"),
        &billing,
    );
    let manifest = billing.join("vibe.toml");
    fs::write(
        &manifest,
        fs::read_to_string(&manifest)
            .unwrap()
            .replace("'payments'", "'billing'"),
    )
    .unwrap();
    w.install_package("billing", "1.0.0");
    let retry = "spec://org.example/payments/FEAT-004#RETRY";
    let bill = "spec://org.example/billing/FEAT-004#DELIVERY";
    assert_success(w.vibe(&[
        "change",
        "new",
        "--title",
        "EU payouts",
        "--id",
        ID,
        "--from",
        retry,
        "--from",
        ADDRESS,
        "--from",
        ADDRESS,
        "--from",
        bill,
    ]));
    let saved = read_saved_change(w.project.path(), ".", None, ID).unwrap();
    let origins = saved.manifest.origins();
    assert_eq!(origins.len(), 2);
    let mut expected_intent = String::from("# EU payouts\n\n");
    for (origin, (name, addresses)) in origins.iter().zip([
        ("billing", &[bill][..]),
        ("payments", &[ADDRESS, retry][..]),
    ]) {
        let pin = format!("feat:org.example/{name}@=1.0.0");
        assert_eq!(origin.package, pin);
        let slot = common::slot_dir(&format!("org.example.{name}"), "1.0.0");
        let record =
            vibe_workspace::vibedeps::read_slot_record(&w.project.path().join(slot)).unwrap();
        let digest = |path: &str| {
            format!(
                "sha256:{}",
                record.files.iter().find(|f| f.path == path).unwrap().sha256
            )
        };
        assert_eq!(origin.manifest_sha256, digest("vibe.toml"));
        assert_eq!(origin.documents.len(), addresses.len());
        for (doc, address) in origin.documents.iter().zip(addresses) {
            assert_eq!(doc.address, *address);
            assert_eq!(doc.sha256, digest(&common::spec_rel("FEAT-004.md")));
            expected_intent.push_str(&format!("Origin: {address} ({pin})\n"));
        }
    }
    expected_intent.push_str("\nDescribe the intended change here.\n");
    assert_eq!(
        fs::read_to_string(w.change_dir(ID).join("intent.md")).unwrap(),
        expected_intent
    );
    let before = w.snapshot(ID);
    let duplicate = w.vibe(&["change", "new", "--title", "Replacement", "--id", ID]);
    assert_eq!(duplicate.status.code(), Some(1));
    assert_eq!(w.snapshot(ID), before);
    let invalid = w.vibe(&[
        "change",
        "new",
        "--title",
        "Invalid",
        "--id",
        "invalid",
        "--from",
        ADDRESS,
        "--from",
        "spec://org.example/unlocked/FEAT-004#DELIVERY",
    ]);
    assert_eq!(invalid.status.code(), Some(1));
    assert!(!w.change_dir("invalid").exists());
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-SCAFFOLD")]
fn foundation_local_scaffold_uses_selected_member() {
    let w = ChangeWorld::installed();
    let member = "members/shop";
    let root = w.project.path();
    let manifest = root.join("vibe.toml");
    let text = fs::read_to_string(&manifest).unwrap() + "\n[workspace]\nmembers=['members/shop']\n";
    fs::write(&manifest, &text).unwrap();
    fs::create_dir_all(root.join(member)).unwrap();
    fs::write(
        root.join(member).join("vibe.toml"),
        "[project]\ngroup='org.consumer'\nname='shop'\nversion='1.0.0'\n",
    )
    .unwrap();
    assert_success(w.vibe(&[
        "change", "new", "--path", member, "--title", "Shop", "--id", ID, "--from", ADDRESS,
    ]));
    let saved = read_saved_change(&root.join(member), member, None, ID).unwrap();
    assert_eq!(saved.manifest.selected_node(), member);
    assert!(!w.change_dir(ID).exists());
    assert_eq!(fs::read_to_string(manifest).unwrap(), text);
    let pristine = w.vibe(&["--json", "change", "check", ID, "--path", member]);
    assert_eq!(pristine.status.code(), Some(1));
    let dir = root.join(member).join("vibevm/vibespecs/changes").join(ID);
    for (name, body) in [
        ("intent.md", "Enable payouts for the shop."),
        ("acceptance.md", "- [ ] Verify a shop payout succeeds."),
    ] {
        assert!(
            String::from_utf8_lossy(&pristine.stdout)
                .contains(&format!("untouched {name} scaffold"))
        );
        fs::write(dir.join(name), body).unwrap();
    }
    for verb in ["show", "check"] {
        assert_success(w.vibe(&["change", verb, ID, "--path", member]));
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-SCAFFOLD")]
fn new_from_installed_origin_writes_a_valid_change() {
    let w = ChangeWorld::installed();
    w.new_change();
    let dir = w.change_dir(ID);
    assert_eq!(
        fs::read_to_string(dir.join("intent.md")).unwrap(),
        format!(
            "# EU payouts\n\nOrigin: {ADDRESS} (feat:org.example/payments@=1.0.0)\n\nDescribe the intended change here.\n"
        )
    );
    assert_eq!(
        fs::read_to_string(dir.join("acceptance.md")).unwrap(),
        "# Acceptance: EU payouts\n\n- [ ] Describe how a reviewer confirms the change.\n"
    );
    let text = fs::read_to_string(dir.join("change.toml")).unwrap();
    for line in [
        "package = \"feat:org.example/payments@=1.0.0\"".to_string(),
        "slug = \"eu-payouts\"".to_string(),
        format!("manifest_sha256 = \"{}\"", w.slot_sha("1.0.0", "vibe.toml")),
        format!(
            "sha256 = \"{}\"",
            w.slot_sha("1.0.0", &common::spec_rel("FEAT-004.md"))
        ),
    ] {
        assert!(text.lines().any(|s| s == line), "missing {line}");
    }
    vibe_requirements::change::read_saved_change(w.project.path(), ".", None, ID).unwrap();
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-SCAFFOLD")]
fn new_refuses_an_existing_change_directory() {
    let w = ChangeWorld::installed();
    w.new_change();
    fs::write(w.change_dir(ID).join("intent.md"), "hand-edited intent\n").unwrap();
    let before = w.snapshot(ID);
    let out = w.vibe(&[
        "change",
        "new",
        "--from",
        ADDRESS,
        "--title",
        "EU payouts",
        "--id",
        ID,
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("already exists"));
    assert_eq!(w.snapshot(ID), before);
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-SCAFFOLD")]
fn new_generates_a_chg_id_and_reports_json() {
    let w = ChangeWorld::installed();
    let out = w.vibe(&[
        "--json",
        "change",
        "new",
        "--from",
        ADDRESS,
        "--title",
        "EU payouts",
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let id = doc["change_id"].as_str().unwrap();
    let hex = id.strip_prefix("chg-").unwrap();
    assert_eq!(hex.len(), 32);
    assert!(
        hex.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    );
    assert!(w.change_dir(id).is_dir());
    assert_eq!(
        w.project.path().join(doc["directory"].as_str().unwrap()),
        w.change_dir(id)
    );
    assert_eq!(
        doc["files"],
        serde_json::json!(["intent.md", "acceptance.md", "change.toml"])
    );
}
