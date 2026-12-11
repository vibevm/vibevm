//! Public fold and specmap surfaces, including overlay-only addresses.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND");
mod overlay_support;
use overlay_support::{ID, Overlay};
use std::{collections::BTreeMap, fs, path::Path, process::Output};

fn ok(out: Output) -> String {
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}
fn put(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}
fn configure(root: &Path) {
    put(
        root,
        "specmap.toml",
        "namespace='nick'\nscan_roots=['crates/*']\nspec_roots=['vibevm/vibespecs/common']\n",
    );
    let ws = vibe_workspace::Workspace::load(root).unwrap();
    vibe_workspace::specmap_authority::publish(
        &ws,
        root,
        &BTreeMap::from([(".".into(), Vec::new())]),
    )
    .unwrap();
}
fn edges(root: &Path, uris: &[&str]) {
    let mut code = String::new();
    for (i, u) in uris.iter().enumerate() {
        code.push_str(&format!(
            "#[spec(implements = \"spec://{u}\")]\npub fn f{i}() {{}}\n"
        ));
    }
    put(root, "crates/c/src/lib.rs", &code);
}
fn native() -> Overlay {
    let o = Overlay::new("schema=1", &[]);
    let doc = "spec://org.fixture/alpha/common/NEW";
    ok(o.vibe(&[
        "change",
        "op",
        "add-doc",
        "--change",
        ID,
        "--target",
        doc,
        "--title",
        "New document",
        "--pin",
    ]));
    ok(o.vibe(&[
        "change",
        "op",
        "add",
        "--change",
        ID,
        "--target",
        &format!("{doc}#FEATURE"),
        "--parent",
        doc,
        "--title",
        "Feature",
        "--kind",
        "req",
        "--key",
        "Feature",
        "--pin",
    ]));
    fs::write(o.change_dir().join("payload/op-002.xml"), r#"<spec xmlns="https://vibevm.org/spec/1"><FEATURE title="Feature" kind="req" key="Feature"><p><CLOCK fact="true" status="impl/done">Use a timer.</CLOCK></p></FEATURE></spec>"#).unwrap();
    o
}
#[test]
fn fold_and_apply_alias_both_work() {
    let o = native();
    let plan = |cmd| {
        serde_json::from_str::<serde_json::Value>(&ok(o.vibe(&[
            "--json",
            "change",
            cmd,
            ID,
            "--plan-only",
        ])))
        .unwrap()
    };
    let fold = plan("fold");
    assert_eq!(fold["protocol"], "vibe-fold-plan/1");
    assert_eq!(fold, plan("apply"));
}
#[test]
fn specmap_missing_config_exits_zero_with_or_without_change() {
    let o = Overlay::new("schema=1", &[]);
    for args in [
        vec!["specmap"],
        vec!["specmap", "--check"],
        vec!["specmap", "--check", "--with-change", "absent"],
    ] {
        assert!(ok(o.vibe(&args)).contains("skipped: no specmap.toml"));
    }
    assert!(!o.vibe(&["specmap", "--with-change", ID]).status.success());
}
#[test]
fn specmap_check_with_change_native_add_doc_root_inline_fact_and_nickname() {
    let o = native();
    let root = o.root.path();
    configure(root);
    edges(
        root,
        &[
            "nick/common/NEW#root",
            "org.fixture/alpha/common/NEW#FEATURE",
            "nick/common/NEW#CLOCK",
        ],
    );
    put(root, "specmap.json", "stale");
    assert!(!o.vibe(&["specmap", "--check"]).status.success());
    let args = ["specmap", "--check", "--with-change", ID];
    ok(o.vibe(&args));
    assert_eq!(fs::read(root.join("specmap.json")).unwrap(), b"stale");
    edges(root, &["org.fixture/alpha/common/NEW#TYPO"]);
    assert!(!o.vibe(&args).status.success());
}
#[test]
fn specmap_check_with_change_openspec_and_speckit() {
    for (dialect, edition, dir, id, address) in [
        (
            "openspec",
            "2.2",
            "openspec",
            "openspec:extend",
            "openspec/session#Remember_me",
        ),
        (
            "speckit",
            "1.4",
            ".",
            "speckit:001-cart",
            "speckit/001-cart/spec#FR-001",
        ),
    ] {
        let o = Overlay::new("schema=1", &[]);
        let root = o.root.path();
        put(
            root,
            "vibe.toml",
            &format!(
                "[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n[[project.sources]]\ndirectory='{dir}'\nmedia='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='{dialect}'\nedition='{edition}'\nmount='{dialect}'\n"
            ),
        );
        if dialect == "openspec" {
            put(
                root,
                "openspec/specs/session/spec.md",
                "# Session\n\n## Purpose\n\nKeep users signed in between requests.\n\n## Requirements\n\n### Requirement: Idle timeout\n\nThe system SHALL end idle sessions.\n\n#### Scenario: Timeout\n\n- **WHEN** idle\n- **THEN** sign out\n",
            );
            put(
                root,
                "openspec/changes/extend/specs/session/spec.md",
                "## ADDED Requirements\n\n### Requirement: Remember me\n\nThe system SHALL remember sessions.\n\n#### Scenario: Return\n\n- **WHEN** returning\n- **THEN** restore session\n",
            );
            ok(o.vibe(&["change", "pin", id]));
        } else {
            put(
                root,
                "specs/001-cart/spec.md",
                "# Feature Specification: Cart\n\n### Functional Requirements\n- **FR-001**: Show the cart count.\n",
            );
        }
        configure(root);
        edges(root, &[&format!("nick/{address}")]);
        let check = ["specmap", "--check", "--with-change", id];
        assert!(!o.vibe(&["specmap", "--check"]).status.success());
        ok(o.vibe(&check));
        edges(root, &[&format!("nick/{address}-typo")]);
        assert!(!o.vibe(&check).status.success());
    }
}
#[test]
fn specmap_project_write_and_post_fold_check() {
    let o = native();
    let root = o.root.path();
    configure(root);
    ok(o.vibe(&["change", "fold", ID]));
    edges(root, &["nick/common/NEW#FEATURE"]);
    ok(o.vibe(&["specmap"]));
    assert!(root.join("specmap.json").is_file());
    ok(o.vibe(&["specmap", "--check"]));
    put(root, "specmap.json", "stale");
    assert!(!o.vibe(&["specmap", "--check"]).status.success());
}
