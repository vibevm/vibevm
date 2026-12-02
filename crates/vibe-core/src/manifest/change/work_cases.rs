//! Epoch-1 work item extensions preserve the structural identities.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#WORK-ITEM-EXTENSIONS");
use super::*;
use std::path::Path;

const ID: &str = "chg-0123456789abcdef0123456789abcdef";
const TEXT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../formats/corpora/change-manifest/e1/valid/representative.toml"
));
const EXTENSIONS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../formats/corpora/change-work/e1/valid/extensions.toml"
));

fn change(text: &str) -> ChangeManifest {
    let c = ChangeContext::for_node(
        &Manifest::parse_str("[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n")
            .unwrap(),
        ".",
        Some(Path::new("docs/custom-specs")),
    )
    .unwrap();
    ChangeManifest::parse_str(text, &c, &c.directory(&ChangeId::parse(ID).unwrap())).unwrap()
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#WORK-ITEM-EXTENSIONS")]
fn work_items_accept_group_parallel_and_serves() {
    let graph = WorkGraph::parse_documents(&[EXTENSIONS]).unwrap();
    let item = graph.item("work-t012").unwrap();
    assert_eq!(item.group.as_deref(), Some("Phase 3: User Story 1"));
    assert!(item.parallel);
    assert_eq!(
        item.serves,
        ["spec://org.acme/auth/speckit/007-remember-me/spec#US1"]
    );
    let other = graph.item("work-t011").unwrap();
    assert_eq!(other.group, None);
    assert!(!other.parallel);
    assert!(other.serves.is_empty());

    let ordered = "schema=1\n[[items]]\nid='work-a'\nserves=['spec://org.acme/auth/x#Z', 'spec://org.acme/auth/x#A']\n";
    let graph = WorkGraph::parse_documents(&[ordered]).unwrap();
    assert_eq!(
        graph.item("work-a").unwrap().serves,
        ["spec://org.acme/auth/x#Z", "spec://org.acme/auth/x#A"]
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#WORK-ITEM-EXTENSIONS")]
fn work_extensions_do_not_enter_the_work_identity() {
    let plain = EXTENSIONS
        .replace("group = 'Phase 3: User Story 1'\n", "")
        .replace("parallel = true\n", "")
        .replace(
            "serves = ['spec://org.acme/auth/speckit/007-remember-me/spec#US1']\n",
            "",
        );
    let c = change(TEXT);
    let with = WorkGraph::parse_documents(&[EXTENSIONS]).unwrap();
    let without = WorkGraph::parse_documents(&[&plain]).unwrap();
    assert_eq!(with.identity(&c).unwrap(), without.identity(&c).unwrap());
    assert_eq!(
        with.contribution_identity(&c, &["work-t012"]).unwrap(),
        without.contribution_identity(&c, &["work-t012"]).unwrap()
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#WORK-ITEM-EXTENSIONS")]
fn work_extensions_refuse_bad_values() {
    let base = "schema=1\n[[items]]\nid='work-a'\n";
    for (extra, field) in [
        ("group=''\n", "work.items.group"),
        ("group=\"a\\u0007b\"\n", "work.items.group"),
        ("serves=['spec://org.acme/auth/x']\n", "work.items.serves"),
        (
            "serves=['spec://org.acme/auth/x#A','spec://org.acme/auth/x#A']\n",
            "work.items.serves",
        ),
        ("serves=['https://example.org/x#A']\n", "work.items.serves"),
        (
            "serves=['spec://org.acme/auth/x#A#B']\n",
            "work.items.serves",
        ),
        ("serves=['spec://org.acme/auth/x#1']\n", "work.items.serves"),
        (
            "serves=['spec://org.acme/auth space/x#A']\n",
            "work.items.serves",
        ),
        ("parallel='yes'\n", "work"),
        ("done=true\n", "work"),
    ] {
        let err = WorkGraph::parse_documents(&[&format!("{base}{extra}")]).unwrap_err();
        assert_eq!(err.kind, ChangeErrorKind::Work, "{extra}");
        assert_eq!(err.field, field, "{extra}");
    }
}
