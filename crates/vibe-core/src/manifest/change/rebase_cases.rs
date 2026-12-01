use super::*;

const ID: &str = "chg-0123456789abcdef0123456789abcdef";
const TEXT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../formats/corpora/change-manifest/e1/valid/representative.toml"
));

fn context() -> ChangeContext {
    ChangeContext::for_node(
        &Manifest::parse_str("[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n")
            .unwrap(),
        ".",
        Some(Path::new("docs/custom-specs")),
    )
    .unwrap()
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-MIGRATION-REPLAY"
)]
fn rebase_rewrites_only_origin_tokens() {
    let context = context();
    let directory = context.directory(&ChangeId::parse(ID).unwrap());
    let manifest_sha = format!("sha256:{}", "c".repeat(64));
    let sha = format!("sha256:{}", "d".repeat(64));
    let docs = [(
        "spec://org.fixture/reusable-intent/FEAT-001#DELIVERY",
        sha.as_str(),
    )];
    let plan = plan_origin_rebase(
        TEXT,
        &context,
        &directory,
        &[OriginRebase {
            package: "feat:org.fixture/reusable-intent@=1.0.0",
            new_package: "feat:org.fixture/reusable-intent@=1.1.0",
            new_manifest_sha256: &manifest_sha,
            documents: &docs,
        }],
    )
    .unwrap();
    assert_eq!(plan.before, TEXT);
    assert_eq!(
        plan.after,
        TEXT.replacen("@=1.0.0", "@=1.1.0", 1)
            .replacen(&"a".repeat(64), &"c".repeat(64), 1)
            .replacen(&"b".repeat(64), &"d".repeat(64), 1)
    );
    assert_eq!(plan.edits.len(), 3);
    assert!(plan.checked.origins()[0].package.ends_with("@=1.1.0"));
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-MIGRATION-REPLAY"
)]
fn rebase_refuses_unknown_origin_pin() {
    let context = context();
    let directory = context.directory(&ChangeId::parse(ID).unwrap());
    let err = plan_origin_rebase(
        TEXT,
        &context,
        &directory,
        &[OriginRebase {
            package: "feat:org.fixture/other@=1.0.0",
            new_package: "feat:org.fixture/other@=1.1.0",
            new_manifest_sha256: &format!("sha256:{}", "c".repeat(64)),
            documents: &[],
        }],
    )
    .unwrap_err();
    assert_eq!(err.kind, ChangeErrorKind::Origin);
    assert_eq!(err.field, "rebase.package");
}
