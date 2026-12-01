//! Pure origin rebase proposal over the exact token replay law; it grants no write.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-MIGRATION-REPLAY");
use super::*;
use crate::manifest::MigrationTokenEdit;
use toml_edit::{Item, Value};

/// Replacement pins for one origin. Each document pair is its address and new digest.
/// ```
/// use vibe_core::manifest::change::OriginRebase;
/// let docs = [("spec://org.example/intent/FEAT-001#DELIVERY", "sha256:00")];
/// let r = OriginRebase { package: "feat:org.example/intent@=1.0.0",
///     new_package: "feat:org.example/intent@=1.1.0", new_manifest_sha256: "sha256:00", documents: &docs };
/// assert_eq!(r.documents.len(), 1);
/// ```
#[derive(Debug, Clone, Copy)]
pub struct OriginRebase<'a> {
    pub package: &'a str,
    pub new_package: &'a str,
    pub new_manifest_sha256: &'a str,
    pub documents: &'a [(&'a str, &'a str)],
}

/// The exact source, proposed text, replayable edits and validated result.
/// ```
/// # use std::path::Path;
/// # use vibe_core::manifest::{Manifest, change::*};
/// # let text = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../formats/corpora/change-manifest/e1/valid/representative.toml"));
/// # let node = Manifest::parse_str("[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n").unwrap();
/// # let context = ChangeContext::for_node(&node, ".", Some(Path::new("docs/custom-specs"))).unwrap();
/// # let id = ChangeId::parse("chg-0123456789abcdef0123456789abcdef").unwrap();
/// # let directory = context.directory(&id);
/// let plan = plan_origin_rebase(text, &context, &directory, &[OriginRebase {
///     package: "feat:org.fixture/reusable-intent@=1.0.0",
///     new_package: "feat:org.fixture/reusable-intent@=1.1.0",
///     new_manifest_sha256: "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
///     documents: &[],
/// }]).unwrap();
/// assert_eq!(plan.edits.len(), 1);
/// assert!(plan.after.contains("@=1.1.0"));
/// ```
#[derive(Debug, Clone)]
pub struct ChangeRebasePlan {
    pub before: String,
    pub after: String,
    pub edits: Vec<MigrationTokenEdit>,
    pub checked: ChangeManifest,
}

/// Plan replacements in named origin rows without writing the change manifest.
/// ```
/// # use std::path::Path;
/// # use vibe_core::manifest::{Manifest, change::*};
/// # let text = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../formats/corpora/change-manifest/e1/valid/representative.toml"));
/// # let node = Manifest::parse_str("[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n").unwrap();
/// # let context = ChangeContext::for_node(&node, ".", Some(Path::new("docs/custom-specs"))).unwrap();
/// # let id = ChangeId::parse("chg-0123456789abcdef0123456789abcdef").unwrap();
/// # let directory = context.directory(&id);
/// let plan = plan_origin_rebase(text, &context, &directory, &[OriginRebase {
///     package: "feat:org.fixture/reusable-intent@=1.0.0",
///     new_package: "feat:org.fixture/reusable-intent@=1.1.0",
///     new_manifest_sha256: "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
///     documents: &[],
/// }]).unwrap();
/// assert_eq!(plan.edits.len(), 1);
/// assert!(plan.after.contains("@=1.1.0"));
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-MIGRATION-REPLAY"
)]
pub fn plan_origin_rebase(
    text: &str,
    context: &ChangeContext,
    directory: &Path,
    rebases: &[OriginRebase<'_>],
) -> Result<ChangeRebasePlan, ChangeError> {
    ChangeManifest::parse_str(text, context, directory)?;
    let document = toml_edit::Document::parse(text)
        .map_err(|_| invalid(ChangeErrorKind::Syntax, "rebase.document", "invalid TOML"))?;
    let missing_origin = || {
        invalid(
            ChangeErrorKind::Origin,
            "rebase.package",
            "no origin row has this package pin",
        )
    };
    let origins = document
        .get("origins")
        .and_then(Item::as_array_of_tables)
        .ok_or_else(missing_origin)?;
    let mut edits = Vec::new();
    for rebase in rebases {
        let origin = origins
            .iter()
            .find(|row| row.get("package").and_then(Item::as_str) == Some(rebase.package))
            .ok_or_else(missing_origin)?;
        edits.push(token_edit(
            text,
            origin.get("package").and_then(Item::as_value),
            "origins.package",
            rebase.new_package,
        )?);
        edits.push(token_edit(
            text,
            origin.get("manifest_sha256").and_then(Item::as_value),
            "origins.manifest_sha256",
            rebase.new_manifest_sha256,
        )?);
        for &(address, sha) in rebase.documents {
            let row = origin
                .get("documents")
                .and_then(Item::as_array_of_tables)
                .and_then(|rows| {
                    rows.iter()
                        .find(|row| row.get("address").and_then(Item::as_str) == Some(address))
                })
                .ok_or_else(|| {
                    invalid(
                        ChangeErrorKind::Origin,
                        "rebase.documents.address",
                        "origin has no document with this address",
                    )
                })?;
            edits.push(token_edit(
                text,
                row.get("sha256").and_then(Item::as_value),
                "origins.documents.sha256",
                sha,
            )?);
        }
    }
    edits.retain(|edit| edit.before_token != edit.after_token);
    edits.sort_by_key(|edit| edit.before_span.start);
    let after = crate::manifest::replay_authored_tokens(text, &edits).map_err(|_| {
        invalid(
            ChangeErrorKind::Migration,
            "rebase token replay",
            "exact token edit refused",
        )
    })?;
    let checked = ChangeManifest::parse_str(&after, context, directory)?;
    Ok(ChangeRebasePlan {
        before: text.into(),
        after,
        edits,
        checked,
    })
}

fn token_edit(
    text: &str,
    value: Option<&Value>,
    field: &'static str,
    new_value: &str,
) -> Result<MigrationTokenEdit, ChangeError> {
    let missing_span = || {
        invalid(
            ChangeErrorKind::Migration,
            "rebase.span",
            "token has no exact span",
        )
    };
    let span = value.and_then(Value::span).ok_or_else(missing_span)?;
    let before_token = text.get(span.clone()).ok_or_else(missing_span)?;
    // Pins and digests never require a TOML escape. Reject delimiters rather
    // than letting a caller's string introduce syntax outside the value.
    if new_value.contains(['"', '\\']) || new_value.chars().any(char::is_control) {
        return Err(invalid(
            ChangeErrorKind::Origin,
            field,
            "invalid pin or digest token",
        ));
    }
    Ok(MigrationTokenEdit {
        field,
        before_span: span,
        before_token: before_token.into(),
        after_token: format!("\"{new_value}\""),
    })
}
