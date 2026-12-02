//! Pure pin proposal over the exact token replay law; it grants no write.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND");

use super::{ChangeDelta, ChangeManifest, DeltaError, DeltaErrorKind, refusal};
use crate::manifest::{MigrationTokenEdit, replay_authored_tokens};
use std::ops::Range;
use toml_edit::{Item, Table, Value};

/// The operation id and the new `base` wire value (`absent` or a digest).
/// ```
/// use vibe_core::manifest::change::DeltaPin;
/// let p = DeltaPin { operation: "op-1", base: "absent" };
/// assert_eq!(p.base, "absent");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeltaPin<'a> {
    pub operation: &'a str,
    pub base: &'a str,
}

/// Exact pin edits in original byte coordinates and the proposed delta text.
/// ```
/// # use std::path::Path;
/// # use vibe_core::manifest::Manifest;
/// # use vibe_core::manifest::change::*;
/// # let text=include_str!(concat!(env!("CARGO_MANIFEST_DIR"),"/../../formats/corpora/change-manifest/e1/valid/representative.toml"));
/// # let node=Manifest::parse_str("[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n").unwrap();
/// # let context=ChangeContext::for_node(&node,".",Some(Path::new("docs/custom-specs"))).unwrap();
/// # let id=ChangeId::parse("chg-0123456789abcdef0123456789abcdef").unwrap();
/// # let change=ChangeManifest::parse_str(text,&context,&context.directory(&id)).unwrap();
/// let text = "schema = 1\n[[operation]]\nid = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\n";
/// let digest = format!("sha256:{}", "c".repeat(64));
/// let plan = plan_delta_pins(text, &change, &[DeltaPin { operation: "op-1", base: &digest }]).unwrap();
/// assert_eq!(plan.edits.len(), 1);
/// assert!(plan.after.ends_with(&format!("#A\"\nbase = \"{digest}\"\n")));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeltaPinPlan {
    pub before: String,
    pub after: String,
    pub edits: Vec<MigrationTokenEdit>,
}

/// Plan and validate pin replacements or insertions without reading or writing files.
/// ```
/// # use std::path::Path;
/// # use vibe_core::manifest::Manifest;
/// # use vibe_core::manifest::change::*;
/// # let text=include_str!(concat!(env!("CARGO_MANIFEST_DIR"),"/../../formats/corpora/change-manifest/e1/valid/representative.toml"));
/// # let node=Manifest::parse_str("[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n").unwrap();
/// # let context=ChangeContext::for_node(&node,".",Some(Path::new("docs/custom-specs"))).unwrap();
/// # let id=ChangeId::parse("chg-0123456789abcdef0123456789abcdef").unwrap();
/// # let change=ChangeManifest::parse_str(text,&context,&context.directory(&id)).unwrap();
/// let text = "schema = 1\n[[operation]]\nid = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\n";
/// let digest = format!("sha256:{}", "c".repeat(64));
/// let plan = plan_delta_pins(text, &change, &[DeltaPin { operation: "op-1", base: &digest }]).unwrap();
/// assert_eq!(plan.edits.len(), 1);
/// assert!(plan.after.ends_with(&format!("#A\"\nbase = \"{digest}\"\n")));
/// ```
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND")]
pub fn plan_delta_pins(
    text: &str,
    change: &ChangeManifest,
    pins: &[DeltaPin<'_>],
) -> Result<DeltaPinPlan, DeltaError> {
    ChangeDelta::parse_str(text, change)?;
    let document_error = |key, reason| refusal(DeltaErrorKind::Syntax, "document", key, reason);
    let document = toml_edit::Document::parse(text)
        .map_err(|_| document_error("document", "not a TOML document"))?;
    let mut edits = Vec::new();
    if !pins.is_empty() {
        let operations = document
            .get("operation")
            .and_then(Item::as_array_of_tables)
            .ok_or_else(|| {
                document_error(
                    "operation",
                    "pins are written only into [[operation]] tables",
                )
            })?;
        for &pin in pins {
            let table = operations
                .iter()
                .find(|t| t.get("id").and_then(Item::as_str) == Some(pin.operation))
                .ok_or_else(|| {
                    refusal(
                        DeltaErrorKind::OperationId,
                        pin.operation,
                        "id",
                        "no operation has this id",
                    )
                })?;
            let edit = pin_edit(text, table, pin)?;
            if edit.before_token != edit.after_token {
                edits.push(edit);
            }
        }
    }
    edits.sort_by_key(|e| e.before_span.start);
    let after = replay_authored_tokens(text, &edits)
        .map_err(|_| document_error("document", "exact token edit refused"))?;
    ChangeDelta::parse_str(&after, change)?;
    Ok(DeltaPinPlan {
        before: text.into(),
        after,
        edits,
    })
}

fn pin_edit(
    text: &str,
    table: &Table,
    pin: DeltaPin<'_>,
) -> Result<MigrationTokenEdit, DeltaError> {
    let key = if table.contains_key("base") {
        "base"
    } else {
        "target"
    };
    let missing = || {
        refusal(
            DeltaErrorKind::Syntax,
            pin.operation,
            key,
            "token has no exact span",
        )
    };
    let span = table
        .get(key)
        .and_then(Item::as_value)
        .and_then(Value::span)
        .ok_or_else(missing)?;
    let original = text.get(span.clone()).ok_or_else(missing)?;
    // Quote the supplied string as data: even an invalid pin must not add TOML syntax.
    let quoted = serde_json::Value::from(pin.base).to_string();
    let (before_span, before_token, after_token) = if key == "base" {
        (span, original.into(), quoted)
    } else {
        insertion(text, span, &quoted)
    };
    Ok(MigrationTokenEdit {
        field: "operation.base",
        before_span,
        before_token,
        after_token,
    })
}

fn insertion(text: &str, target: Range<usize>, quoted: &str) -> (Range<usize>, String, String) {
    let prefix = &text[..target.start];
    let line = prefix.rsplit('\n').next().unwrap_or_default();
    let indent = &line[..line.len() - line.trim_start_matches([' ', '\t']).len()];
    let (pos, token) = if let Some(offset) = text[target.end..].find('\n') {
        let pos = target.end + offset + 1;
        let ending = if text[..pos].ends_with("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        (pos, format!("{indent}base = {quoted}{ending}"))
    } else {
        (text.len(), format!("\n{indent}base = {quoted}"))
    };
    (pos..pos, String::new(), token)
}
