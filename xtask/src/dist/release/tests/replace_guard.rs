use super::prepare::prepare;
use super::*;

#[test]
fn prepare_refuses_to_replace_a_published_release_without_the_flag() {
    let host = MockHost::draft();
    host.release.borrow_mut().as_mut().unwrap().draft = false;
    let error = prepare(&host, false)
        .expect_err("a published release must not be replaced without the flag")
        .to_string();
    assert!(error.contains("release `v1.0.0` is already published"));
    assert!(error.contains("Pass --replace-published"));
    assert_eq!(
        host.release.borrow().as_ref().map(|r| (r.id, r.draft)),
        Some((7, false))
    );
    assert_eq!(host.operations.borrow().as_slice(), ["tag-find", "find"]);
}

#[test]
fn prepare_replaces_a_draft_without_the_flag() {
    let host = MockHost::draft();
    let result = prepare(&host, false).unwrap();
    assert!(result.draft);
    assert_eq!(result.id, 8);
    assert_eq!(
        host.operations.borrow().as_slice(),
        ["tag-find", "find", "delete:7", "create"]
    );
}

#[derive(clap::Parser)]
struct DistCli {
    #[command(subcommand)]
    command: crate::dist::DistCommand,
}

#[test]
fn dist_prepare_parses_the_replace_published_flag() {
    use clap::Parser;
    let with_flag = DistCli::try_parse_from([
        "xtask",
        "prepare",
        "--version",
        "1.0.0",
        "--replace-published",
    ])
    .unwrap();
    assert!(
        matches!(with_flag.command, crate::dist::DistCommand::Prepare {ref version, replace_published: true} if version == "1.0.0")
    );
    let without_flag = DistCli::try_parse_from(["xtask", "prepare", "--version", "1.0.0"]).unwrap();
    assert!(matches!(
        without_flag.command,
        crate::dist::DistCommand::Prepare {
            replace_published: false,
            ..
        }
    ));
}

#[test]
fn prepare_validates_the_prepositioned_tag_before_replacing_the_release() {
    let host = MockHost::draft();
    host.release.borrow_mut().as_mut().unwrap().draft = false;
    host.seed("old.zip".to_string(), b"old".to_vec());
    let result = prepare(&host, true).unwrap();
    assert!(result.draft);
    assert_eq!(result.id, 8);
    assert_eq!(host.moved_to.borrow().as_deref(), None);
    assert!(host.assets.borrow().is_empty());
    assert_eq!(
        host.operations.borrow().as_slice(),
        ["tag-find", "find", "delete:7", "create"]
    );
}

#[test]
fn prepare_without_a_tag_creates_it_before_the_draft() {
    let host = MockHost::draft();
    *host.release.borrow_mut() = None;
    host.tag_present.set(false);

    let result = prepare(&host, false).unwrap();

    assert!(result.draft);
    assert_eq!(result.id, 8);
    assert_eq!(host.moved_to.borrow().as_deref(), Some(COMMIT));
    assert_eq!(
        host.operations.borrow().as_slice(),
        ["tag-find", "tag-create", "find", "create"]
    );
}

#[test]
fn prepare_refuses_a_tag_update_response_with_wrong_provenance() {
    let host = MockHost::draft();
    *host.release.borrow_mut() = None;
    *host.tag_kind.borrow_mut() = "tag".to_string();
    let error = prepare(&host, false)
        .expect_err("an indirect or wrong tag object must be refused")
        .to_string();
    assert!(error.contains("tag provenance mismatch"));
    assert!(host.release.borrow().is_none());
    assert_eq!(host.operations.borrow().as_slice(), ["tag-find"]);
}

#[test]
fn prepare_refuses_a_foreign_tag_of_a_published_release() {
    let host = MockHost::draft();
    host.release.borrow_mut().as_mut().unwrap().draft = false;
    *host.moved_to.borrow_mut() = Some(TREE.to_string());

    let error = prepare(&host, true)
        .expect_err("a published release's tag is never moved")
        .to_string();

    assert!(error.contains("tag provenance mismatch"));
    assert_eq!(host.moved_to.borrow().as_deref(), Some(TREE));
    assert!(
        host.release.borrow().as_ref().is_some_and(|r| !r.draft),
        "published release must remain untouched"
    );
    assert!(!host.operations.borrow().iter().any(|op| op == "tag-move"));
    assert_eq!(host.operations.borrow().as_slice(), ["tag-find", "find"]);
}
