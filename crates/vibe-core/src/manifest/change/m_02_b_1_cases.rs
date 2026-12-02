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
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-AUTHORED-GRAMMAR"
)]
fn connected_epoch_one_parse() {
    let context = context();
    let id = ChangeId::parse(ID).unwrap();
    let directory = context.directory(&id);
    let change = ChangeManifest::parse_str(TEXT, &context, &directory).unwrap();
    assert_eq!(change.id().as_str(), ID);
    assert_eq!(change.origins().len(), 1);
    assert_eq!(change.documents().len(), 3);
    assert_eq!(
        change.metadata()["user_value"].as_str(),
        Some("Preserve me")
    );
    assert_eq!(
        change.directory(),
        Path::new("docs/custom-specs/changes/chg-0123456789abcdef0123456789abcdef")
    );
}
#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-AUTHORED-GRAMMAR"
)]
fn title_slug_rename_preserves_directory_and_address() {
    let c = context();
    let id = ChangeId::parse(ID).unwrap();
    let dir = c.directory(&id);
    let a = ChangeManifest::parse_str(TEXT, &c, &dir).unwrap();
    let changed = TEXT
        .replace("first-title", "renamed-slug")
        .replace("Initial user title", "A new display title");
    let b = ChangeManifest::parse_str(&changed, &c, &dir).unwrap();
    assert_ne!(a.title(), b.title());
    assert_ne!(a.slug(), b.slug());
    assert_eq!(a.id(), b.id());
    assert_eq!(a.directory(), b.directory());
    assert_eq!(
        c.document_address(a.id(), "intent.md").unwrap(),
        c.document_address(b.id(), "intent.md").unwrap()
    );
}
#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-AUTHORED-GRAMMAR"
)]
fn unknown_epochs_and_duplicate_ids_refuse() {
    let c = context();
    let dir = c.directory(&ChangeId::parse(ID).unwrap());
    let bad = TEXT.replacen("schema = 1", "schema = 9", 1);
    assert_eq!(
        ChangeManifest::parse_str(&bad, &c, &dir).unwrap_err().kind,
        ChangeErrorKind::UnknownEpoch
    );
    let a = ChangeManifest::parse_str(TEXT, &c, &dir).unwrap();
    assert_eq!(
        validate_change_catalog(&[a.clone(), a]).unwrap_err().kind,
        ChangeErrorKind::DuplicateId
    );
    for invalid_id in [
        "mutable slug",
        "chg-0123456789abcdef0123456789abcdeF",
        "../outside",
    ] {
        assert_eq!(
            ChangeId::parse(invalid_id).unwrap_err().kind,
            ChangeErrorKind::Identity
        );
    }
}
#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-AUTHORED-GRAMMAR"
)]
fn escaping_and_closure_input_roles_refuse() {
    let c = context();
    let dir = c.directory(&ChangeId::parse(ID).unwrap());
    for path in ["../intent.md", "/absolute.md", "C:/intent.md"] {
        let bad = TEXT.replace("path = \"intent.md\"", &format!("path = {path:?}"));
        assert_eq!(
            ChangeManifest::parse_str(&bad, &c, &dir).unwrap_err().kind,
            ChangeErrorKind::Path
        );
    }
    let bad = TEXT.replace(
        "path = \"closure.md\"\nnormative = false\ninput = false",
        "path = \"closure.md\"\nnormative = true\ninput = true",
    );
    assert_eq!(
        ChangeManifest::parse_str(&bad, &c, &dir).unwrap_err().kind,
        ChangeErrorKind::Role
    );
    let alias = TEXT.replace("path = \"closure.md\"", "path = \"intent.md\"");
    assert_eq!(
        ChangeManifest::parse_str(&alias, &c, &dir)
            .unwrap_err()
            .kind,
        ChangeErrorKind::DuplicatePath
    );
}
#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-AUTHORED-GRAMMAR"
)]
fn migration_preserves_comments_and_user_values() {
    let c = context();
    let dir = c.directory(&ChangeId::parse(ID).unwrap());
    let pilot = TEXT.replacen("schema = 1", "schema = 0", 1);
    let p = plan_change_migration(
        &pilot,
        &c,
        &dir,
        ChangeMigrationSelection {
            source_epoch: 0,
            target_epoch: 1,
            recipe: CHANGE_UPGRADE,
        },
    )
    .unwrap();
    assert_eq!(p.after, TEXT);
    assert_eq!(p.before, pilot);
    assert_eq!(p.edits.len(), 1);
    assert_eq!(p.checked.metadata()["number"].as_integer(), Some(7));
    let identity = plan_change_migration(
        &p.after,
        &c,
        &dir,
        ChangeMigrationSelection {
            source_epoch: 1,
            target_epoch: 1,
            recipe: CHANGE_IDENTITY,
        },
    )
    .unwrap();
    assert_eq!(identity.before, identity.after);
    assert!(identity.edits.is_empty());
}
#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-AUTHORED-GRAMMAR"
)]
fn migration_refuses_invalid_target_before_proposal() {
    let c = context();
    let dir = c.directory(&ChangeId::parse(ID).unwrap());
    let pilot = TEXT
        .replacen("schema = 1", "schema = 0", 1)
        .replace("path = \"intent.md\"", "path = \"../intent.md\"");
    assert_eq!(
        plan_change_migration(
            &pilot,
            &c,
            &dir,
            ChangeMigrationSelection {
                source_epoch: 0,
                target_epoch: 1,
                recipe: CHANGE_UPGRADE
            }
        )
        .unwrap_err()
        .kind,
        ChangeErrorKind::Path
    );
    assert_eq!(
        plan_change_migration(
            TEXT,
            &c,
            &dir,
            ChangeMigrationSelection {
                source_epoch: 1,
                target_epoch: 1,
                recipe: "unknown"
            }
        )
        .unwrap_err()
        .kind,
        ChangeErrorKind::Migration
    );
}

fn registered_corpus() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let registry: toml::Value =
        toml::from_str(&std::fs::read_to_string(root.join("formats/REGISTRY.toml")).unwrap())
            .unwrap();
    let record = &registry["format"]["change-manifest"];
    assert_eq!(record["epoch"].as_integer(), Some(1));
    assert_eq!(record["schema"].as_str(), Some("none"));
    assert_eq!(record["unknown_fields"].as_str(), Some("deny"));
    root.join(record["corpus"].as_str().unwrap())
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-INDEPENDENT-IDENTITIES"
)]
fn foundation_local_corpus() {
    const BOUND_INTENT: &str =
        "sha256:d458a2344ae4bf1014327d2a9fe8afb0c60331e9cd243a01ed089d72a310157b";
    const LOCAL_INTENT: &str =
        "sha256:59726c85c24f8520c6882e1183fd6bd79e9036a8fedad70641ab04f2f145bc4b";
    const WORK: &str = "sha256:9d54a57e6e75fd576cfae29fa29e1fe227cc69be129fac6c93645cc954939959";
    const DELTA: &str = "sha256:1f70836e575183563ba96de4ec9925f14eb4be59d98287e07814f2d2ec6f6b70";
    let c = context();
    let dir = c.directory(&ChangeId::parse(ID).unwrap());
    let corpus = registered_corpus();
    let inputs = [
        NormativeInput {
            path: "intent.md",
            bytes: b"Intent",
        },
        NormativeInput {
            path: "acceptance.md",
            bytes: b"Accept",
        },
    ];
    let graph = WorkGraph::parse_documents(&[]).unwrap();
    for (file, origins, intent) in [
        (BOUND, 1, BOUND_INTENT),
        (OMITTED, 0, LOCAL_INTENT),
        (EMPTY, 0, LOCAL_INTENT),
    ] {
        let text = std::fs::read_to_string(corpus.join(file)).unwrap();
        let change = ChangeManifest::parse_str(&text, &c, &dir).unwrap();
        assert_eq!(change.origins().len(), origins, "{file}");
        assert_eq!(
            change.intent_identity(&inputs).unwrap().digest(),
            intent,
            "{file}"
        );
        assert_eq!(graph.identity(&change).unwrap().digest(), WORK, "{file}");
        let delta = ChangeDelta::parse_str("schema = 1", &change).unwrap();
        assert_eq!(
            delta.identity(&change, &[]).unwrap().digest(),
            DELTA,
            "{file}"
        );
    }
    for file in INVALID_CAPTURES {
        let text = std::fs::read_to_string(corpus.join(file)).unwrap();
        assert_eq!(
            ChangeManifest::parse_str(&text, &c, &dir).unwrap_err().kind,
            ChangeErrorKind::Origin,
            "{file}"
        );
    }
    let empty = std::fs::read_to_string(corpus.join(EMPTY)).unwrap();
    let wrong_type = empty.replace("origins = []", "origins = false");
    assert_eq!(
        ChangeManifest::parse_str(&wrong_type, &c, &dir)
            .unwrap_err()
            .kind,
        ChangeErrorKind::Syntax
    );
}

// Model the 1.0.13 required wire field and nonempty rule without a second reader.
fn read_1_0_13(text: &str, c: &ChangeContext, dir: &Path) -> Result<(), ChangeErrorKind> {
    let _: Wire = toml::from_str(text).map_err(|_| ChangeErrorKind::Syntax)?;
    let change = ChangeManifest::parse_str(text, c, dir).map_err(|e| e.kind)?;
    if change.origins().is_empty() {
        return Err(ChangeErrorKind::Origin);
    }
    Ok(())
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-LOCAL-ORIGINS")]
fn foundation_local_corpus_compatibility() {
    const OLD_OMITTED: ChangeErrorKind = ChangeErrorKind::Syntax;
    const OLD_EMPTY: ChangeErrorKind = ChangeErrorKind::Origin;
    let c = context();
    let dir = c.directory(&ChangeId::parse(ID).unwrap());
    let corpus = registered_corpus();
    for (file, expected) in [
        (OMITTED, Err(OLD_OMITTED)),
        (EMPTY, Err(OLD_EMPTY)),
        (BOUND, Ok(())),
    ] {
        let text = std::fs::read_to_string(corpus.join(file)).unwrap();
        assert_eq!(read_1_0_13(&text, &c, &dir), expected, "1.0.13: {file}");
        let pilot = text.replacen("schema = 1", "schema = 0", 1);
        let migration = plan_change_migration(
            &pilot,
            &c,
            &dir,
            ChangeMigrationSelection {
                source_epoch: 0,
                target_epoch: 1,
                recipe: CHANGE_UPGRADE,
            },
        );
        match expected {
            Err(kind) => assert_eq!(migration.unwrap_err().kind, kind, "pilot0: {file}"),
            Ok(()) => assert_eq!(migration.unwrap().after, text),
        }
    }
}

const BOUND: &str = "valid/representative.toml";
const OMITTED: &str = "valid/local-omitted.toml";
const EMPTY: &str = "valid/local-empty.toml";
const INVALID_CAPTURES: [&str; 2] = [
    "semantic-gap/duplicate-origin.toml",
    "semantic-gap/malformed-capture.toml",
];

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-AUTHORED-GRAMMAR"
)]
fn registered_authored_corpus_matches_shared_validator() {
    let c = context();
    let dir = c.directory(&ChangeId::parse(ID).unwrap());
    let corpus = registered_corpus();
    for file in [BOUND, OMITTED, EMPTY] {
        let body = std::fs::read_to_string(corpus.join(file)).unwrap();
        ChangeManifest::parse_str(&body, &c, &dir).unwrap();
    }
    for (file, kind) in [
        (
            "semantic-gap/unknown-epoch.toml",
            ChangeErrorKind::UnknownEpoch,
        ),
        ("semantic-gap/escaping-role.toml", ChangeErrorKind::Path),
        ("semantic-gap/closure-input.toml", ChangeErrorKind::Role),
        (
            "structural-invalid/unknown-field.toml",
            ChangeErrorKind::Syntax,
        ),
    ]
    .into_iter()
    .chain(INVALID_CAPTURES.map(|file| (file, ChangeErrorKind::Origin)))
    {
        let body = std::fs::read_to_string(corpus.join(file)).unwrap();
        assert_eq!(
            ChangeManifest::parse_str(&body, &c, &dir).unwrap_err().kind,
            kind
        );
    }
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-AUTHORED-GRAMMAR"
)]
fn raw_origin_uri_cannot_normalize_into_selected_address() {
    let c = context();
    let dir = c.directory(&ChangeId::parse(ID).unwrap());
    let address = "spec://org.fixture/reusable-intent/FEAT-001#DELIVERY";
    for refused in [
        "spec://org.fixture/reusable-intent/./FEAT-001#DELIVERY",
        "spec://org.fixture/reusable-intent/other/../FEAT-001#DELIVERY",
        "spec://org.fixture/reusable-intent//FEAT-001#DELIVERY",
        "spec://org.fixture/reusable-intent/%46EAT-001#DELIVERY",
    ] {
        assert_eq!(TEXT.matches(address).count(), 1);
        let error =
            ChangeManifest::parse_str(&TEXT.replace(address, refused), &c, &dir).unwrap_err();
        assert_eq!(error.kind, ChangeErrorKind::Origin, "{refused}");
        assert_eq!(error.field, "origins.documents.address", "{refused}");
    }
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-AUTHORED-GRAMMAR"
)]
fn pilot_profile_and_origin_declarations_have_explicit_boundaries() {
    let c = context();
    let dir = c.directory(&ChangeId::parse(ID).unwrap());
    for address in [
        "spec://org.fixture/reusable-intent/FEAT-001.md#DELIVERY",
        "spec://org.fixture/reusable-intent/FEAT-001.xml#DELIVERY",
        "spec://org.fixture/reusable-intent/FEAT-001?x=y#DELIVERY",
        "spec://org.other/reusable-intent/FEAT-001#DELIVERY",
        "spec://org.fixture/other/FEAT-001#DELIVERY",
        "spec://org.fixture/reusable-intent/FEAT-001#",
    ] {
        let bad = TEXT.replace(
            "spec://org.fixture/reusable-intent/FEAT-001#DELIVERY",
            address,
        );
        assert_eq!(
            ChangeManifest::parse_str(&bad, &c, &dir).unwrap_err().kind,
            ChangeErrorKind::Origin
        );
    }
    let bootstrap = TEXT.replace(ID, "retained-01");
    let home = c.directory(&ChangeId::parse("retained-01").unwrap());
    assert!(ChangeManifest::parse_str(&bootstrap, &c, &home).is_ok());
    let pilot = bootstrap.replacen("schema = 1", "schema = 0", 1);
    assert_eq!(
        plan_change_migration(
            &pilot,
            &c,
            &home,
            ChangeMigrationSelection {
                source_epoch: 0,
                target_epoch: 1,
                recipe: CHANGE_UPGRADE
            }
        )
        .unwrap_err()
        .kind,
        ChangeErrorKind::Identity
    );
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-DIRECTORY-IDENTITY"
)]
fn document_address_cannot_turn_literal_filename_into_a_fragment() {
    let context = context();
    let id = ChangeId::parse(ID).unwrap();
    for path in ["nested/intent.md", "nested/intent.xml"] {
        assert_eq!(
            context.document_address(&id, path).unwrap(),
            format!("spec://org.fixture/alpha/changes/{ID}/nested/intent")
        );
    }
    let error = context.document_address(&id, "part#one.md").unwrap_err();
    assert_eq!(error.kind, ChangeErrorKind::Path);
    assert_eq!(error.field, "document.path");
    assert_eq!(
        context.document_address(&id, "part%23one.md").unwrap(),
        format!("spec://org.fixture/alpha/changes/{ID}/part%23one")
    );
}
