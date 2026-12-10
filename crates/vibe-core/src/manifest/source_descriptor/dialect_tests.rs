//! Dialect source rows (PROP-081 §1): the fields, the refusals and the mount checks.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-ROW-FIELD-RULES");

use super::*;
use serde_json::{Value, json};

#[test]
fn source_anchor_default_roundtrip() {
    let default: SourceDescriptor = serde_json::from_value(row(json!({}))).unwrap();
    assert_eq!(default.anchor(), SourceAnchor::Project);
    assert!(!serde_json::to_string(&default).unwrap().contains("anchor"));
    let target: SourceDescriptor = serde_json::from_value(row(json!({"anchor":"target"}))).unwrap();
    assert_eq!(target.anchor(), SourceAnchor::Target);
    assert_eq!(
        serde_json::from_str::<SourceDescriptor>(&serde_json::to_string(&target).unwrap()).unwrap(),
        target
    );
    assert!(
        serde_json::from_value::<SourceDescriptor>(row(json!({"anchor":"elsewhere"}))).is_err()
    );
    let mut manifest = Manifest::new_project("demo", "1.0.0");
    manifest.project.as_mut().unwrap().sources = Some(vec![target.clone()]);
    manifest.validate().unwrap();
    let mut package = Manifest::parse_str(&format!("[package]\n{PACKAGE}")).unwrap();
    package.package.as_mut().unwrap().sources = Some(vec![target]);
    assert!(
        package
            .validate()
            .unwrap_err()
            .to_string()
            .contains("anchor")
    );
    let native = json!({"directory":"docs", "media":"text/markdown", "interpretation":"vibe-spec", "role":"spec", "loading":"scan", "anchor":"target"});
    assert!(serde_json::from_value::<SourceDescriptor>(native).is_err());
}

/// The valid dialect row with `changes` applied: a `null` change removes the key.
fn row(changes: Value) -> Value {
    let mut value = json!({
        "directory": "openspec", "media": "text/markdown", "interpretation": "dialect",
        "role": "spec", "loading": "scan",
        "dialect": "openspec", "edition": "2.2", "mount": "openspec"
    });
    if let (Some(base), Some(changes)) = (value.as_object_mut(), changes.as_object()) {
        for (key, change) in changes {
            if change.is_null() {
                base.remove(key);
            } else {
                base.insert(key.clone(), change.clone());
            }
        }
    }
    value
}

fn refusal(value: Value) -> String {
    serde_json::from_value::<SourceDescriptor>(value)
        .unwrap_err()
        .to_string()
}

const PACKAGE: &str = "name = 'demo'\ngroup = 'org.example'\nkind = 'flow'\nversion = '1.1.0'\n";

fn dialect_toml(directory: &str, mount: &str) -> String {
    format!(
        "[[sources]]\ndirectory = '{directory}'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '2.2'\nmount = '{mount}'\n"
    )
}

#[test]
fn a_dialect_row_parses_and_writes_its_eight_keys_in_order() {
    let descriptor: SourceDescriptor = serde_json::from_value(row(json!({}))).unwrap();
    assert_eq!(descriptor.interpretation(), SourceInterpretation::Dialect);
    assert_eq!(
        descriptor.dialect(),
        Some(&DialectSource {
            dialect: "openspec".into(),
            edition: "2.2".into(),
            mount: "openspec".into(),
        })
    );
    assert_eq!(
        serde_json::to_string(&descriptor).unwrap(),
        r#"{"directory":"openspec","media":"text/markdown","interpretation":"dialect","role":"spec","loading":"scan","dialect":"openspec","edition":"2.2","mount":"openspec"}"#
    );
    let native: SourceDescriptor = serde_json::from_value(json!({
        "directory": "docs", "media": "text/markdown", "interpretation": "vibe-spec",
        "role": "spec", "loading": "scan"
    }))
    .unwrap();
    assert_eq!(native.dialect(), None);
    assert!(!serde_json::to_string(&native).unwrap().contains("mount"));
}

#[test]
fn only_a_dialect_row_may_name_the_manifest_root() {
    let root: SourceDescriptor = serde_json::from_value(row(json!({"directory": "."}))).unwrap();
    assert_eq!(root.selector(), &SourceSelector::Directory(".".into()));
    assert_eq!(
        refusal(json!({
            "directory": ".", "media": "text/markdown", "interpretation": "vibe-spec",
            "role": "spec", "loading": "scan"
        })),
        "source path `.`: it carries a `.` or `..` segment"
    );
}

#[test]
fn every_wrong_dialect_row_is_refused_with_its_exact_message() {
    let pair = "source media, interpretation and role are incompatible";
    let cases: Vec<(Value, String)> = vec![
        (
            json!({
                "directory": "docs", "media": "text/markdown", "interpretation": "vibe-spec",
                "role": "spec", "loading": "scan", "mount": "docs"
            }),
            "source keys `dialect`, `edition` and `mount` belong only to interpretation `dialect`".into(),
        ),
        (
            row(json!({"mount": null})),
            "a source row with interpretation `dialect` requires `dialect`, `edition` and `mount`".into(),
        ),
        (
            row(json!({"directory": null, "file": "openspec/spec.md"})),
            "a source row with interpretation `dialect` selects a `directory`, never a `file`".into(),
        ),
        (
            row(json!({"loading": "explicit"})),
            "a source row with interpretation `dialect` requires loading `scan`".into(),
        ),
        (
            row(json!({"dialect": "native"})),
            "source `dialect` must match [a-z][a-z0-9-]* and must not be `native`, got `native`".into(),
        ),
        (
            row(json!({"dialect": "Open"})),
            "source `dialect` must match [a-z][a-z0-9-]* and must not be `native`, got `Open`".into(),
        ),
        (
            row(json!({"edition": "2."})),
            "source `edition` must be decimal numbers joined by `.` such as `2.2`, got `2.`".into(),
        ),
        (
            row(json!({"edition": "v2"})),
            "source `edition` must be decimal numbers joined by `.` such as `2.2`, got `v2`".into(),
        ),
        (
            row(json!({"mount": "Open"})),
            "source `mount` must match [a-z][a-z0-9-]* and must not be boot, changes, common, modules, flows, skills or examples, got `Open`".into(),
        ),
        (
            row(json!({"mount": "common"})),
            "source `mount` must match [a-z][a-z0-9-]* and must not be boot, changes, common, modules, flows, skills or examples, got `common`".into(),
        ),
        (row(json!({"role": "documentation"})), pair.into()),
        (row(json!({"media": "application/xml"})), pair.into()),
    ];
    for (value, message) in cases {
        assert_eq!(refusal(value.clone()), message, "{value}");
    }
}

#[test]
fn check_mount_name_accepts_lowercase_words_and_refuses_the_rest() {
    for good in ["openspec", "speckit", "a", "spec-kit-2"] {
        assert_eq!(check_mount_name(good), Ok(()), "{good}");
    }
    for bad in ["", "Open_Spec", "1abc", "-a", "open spec", "Boot"] {
        assert_eq!(
            check_mount_name(bad),
            Err(MountNameError::Grammar),
            "{bad:?}"
        );
    }
    for reserved in RESERVED_MOUNT_NAMES {
        assert_eq!(
            check_mount_name(reserved),
            Err(MountNameError::Reserved),
            "{reserved}"
        );
    }
    assert_eq!(
        RESERVED_MOUNT_NAMES,
        [
            "boot", "changes", "common", "modules", "flows", "skills", "examples"
        ]
    );
    assert_eq!(mount_directory("openspec"), "vibevm/vibespecs/openspec");
    assert!(MountNameError::Reserved.to_string().starts_with(
        "violates REQ spec://org.vibevm.core/vibevm/common/PROP-079#MOUNT-NAME ; fix: "
    ));
}

#[test]
fn two_dialect_rows_of_one_manifest_never_share_a_mount() {
    let same = "source rows 0 and 1 name the same mount `specs`";
    let package = format!(
        "{PACKAGE}{}{}",
        dialect_toml("openspec", "specs"),
        dialect_toml("other", "specs")
    );
    let error = toml::from_str::<PackageMeta>(&package)
        .unwrap_err()
        .to_string();
    assert!(error.contains(same), "{error}");
    let identical = format!(
        "{PACKAGE}{}{}",
        dialect_toml("openspec", "specs"),
        dialect_toml("openspec", "specs")
    );
    let error = toml::from_str::<PackageMeta>(&identical)
        .unwrap_err()
        .to_string();
    assert!(error.contains(same), "{error}");
    let project = format!(
        "name = 'demo'\nversion = '1.0.0'\n{}{}",
        dialect_toml("a", "one"),
        dialect_toml("b", "one")
    );
    let error = toml::from_str::<crate::manifest::ProjectSection>(&project)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("source rows 0 and 1 name the same mount `one`"),
        "{error}"
    );
    let distinct = format!(
        "{PACKAGE}{}{}",
        dialect_toml("openspec", "openspec"),
        dialect_toml(".", "speckit")
    );
    let parsed: PackageMeta = toml::from_str(&distinct).unwrap();
    assert_eq!(parsed.sources.as_ref().map(Vec::len), Some(2));
}

#[test]
fn no_row_may_lie_inside_the_mount_directory_of_a_dialect_row() {
    let inside = format!(
        "{PACKAGE}{}[[sources]]\nfile = 'vibevm/vibespecs/openspec/x.xml'\nmedia = 'application/xml'\ninterpretation = 'vibe-spec'\nrole = 'spec'\nloading = 'scan'\n",
        dialect_toml("openspec", "openspec")
    );
    let error = toml::from_str::<PackageMeta>(&inside)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("source path `vibevm/vibespecs/openspec/x.xml` lies inside `vibevm/vibespecs/openspec`, the lowered tree of the dialect row with mount `openspec`"),
        "{error}"
    );
    let itself = format!(
        "{PACKAGE}{}",
        dialect_toml("vibevm/vibespecs/openspec", "openspec")
    );
    let error = toml::from_str::<PackageMeta>(&itself)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains(
            "source path `vibevm/vibespecs/openspec` lies inside `vibevm/vibespecs/openspec`"
        ),
        "{error}"
    );
    let around = format!(
        "{PACKAGE}{}[[sources]]\ndirectory = 'vibevm/vibespecs'\nmedia = 'application/xml'\ninterpretation = 'vibe-spec'\nrole = 'spec'\nloading = 'scan'\n",
        dialect_toml("openspec", "openspec")
    );
    assert!(toml::from_str::<PackageMeta>(&around).is_ok());
}
