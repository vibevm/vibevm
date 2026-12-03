//! Line-addressed Kiro source observations. Only an explicit mapping can propose a steering norm.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-KIRO-AND-SCHEMAS");
use super::import_dialect::{ImportPreview, sort_rows};
use crate::{diagnose::join, error::WorkflowErrorCode as Error, state::sha256};
use serde_json::json;
use specmark::spec;
use vibe_safefs::{ChildKind, Pinned, Project};

type Files = Vec<(String, Vec<u8>)>;
type Result<T> = std::result::Result<T, Error>;

// Only the two documented path shapes are inputs, including for the held reader.
fn steering(path: &str) -> Option<bool> {
    match path.split('/').collect::<Vec<_>>().as_slice() {
        [".kiro", "steering", file] if file.ends_with(".md") => Some(true),
        [".kiro", "specs", name, "requirements.md"] if !name.is_empty() => Some(false),
        _ => None,
    }
}

fn unsafe_path<E>(_: E) -> Error {
    Error::UnsafePath
}
fn held_files(project: &Project, dir: &Pinned) -> Result<Files> {
    let mut files = Files::new();
    let Some(kiro) = dir.open_child_checked(".kiro").map_err(unsafe_path)? else {
        return Ok(files);
    };
    for folder in ["specs", "steering"] {
        let Some(sub) = kiro.open_child_checked(folder).map_err(unsafe_path)? else {
            continue;
        };
        for name in project.child_names(&sub).map_err(unsafe_path)? {
            let rel = match (folder, sub.child_kind(&name).map_err(unsafe_path)?) {
                ("steering", Some(ChildKind::Regular)) if name.ends_with(".md") => name,
                ("specs", Some(ChildKind::Directory)) => format!("{name}/requirements.md"),
                _ => continue,
            };
            if let Some(bytes) = project
                .read_source_bytes_in(&sub, &rel)
                .map_err(unsafe_path)?
            {
                files.push((format!(".kiro/{folder}/{rel}"), bytes));
            }
        }
    }
    Ok(files)
}

struct Clause<'a> {
    trigger: Option<&'static str>,
    condition: Option<&'a str>,
    subject: &'a str,
    response: &'a str,
}
fn keyword<'a>(s: &'a str, word: &str) -> Option<&'a str> {
    let (prefix, rest) = s.split_at_checked(word.len())?;
    (prefix.eq_ignore_ascii_case(word)
        && (rest.is_empty() || rest.starts_with(char::is_whitespace)))
    .then(|| rest.trim_start())
}
fn clause(line: &str) -> Option<Clause<'_>> {
    let (mut text, mut trigger, mut condition) = (line, None, None);
    for word in ["WHEN", "WHILE", "IF"] {
        if let Some(tail) = keyword(text, word) {
            let (left, right) = tail.split_once(',')?;
            if left.trim().is_empty() {
                return None;
            }
            trigger = Some(word);
            condition = Some(left.trim());
            text = right.trim_start();
            if word == "IF" {
                text = keyword(text, "THEN").unwrap_or(text);
            }
            break;
        }
    }
    let mut pos = 0;
    let (subject, response) = loop {
        let rest = text[pos..].trim_start();
        if let Some(response) = keyword(rest, "SHALL") {
            break (text[..text.len() - rest.len()].trim_end(), response);
        }
        pos = text.len() - rest.len() + rest.find(char::is_whitespace)?;
    };
    if subject.is_empty() || subject.contains(',') || !response.contains(char::is_alphanumeric) {
        return None;
    }
    Some(Clause {
        trigger,
        condition,
        subject,
        response,
    })
}

fn identifier(s: &str) -> (Option<&str>, &str) {
    if let Some((id, text)) = s.split_once(':')
        && id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    {
        (Some(id), text.trim_start())
    } else {
        (None, s)
    }
}

/// Preview files relative to the selected Kiro domain, without reading or writing the filesystem.
/// ```
/// let preview = vibe_workflow::tracks::import_kiro::preview(&[])?;
/// assert!(preview.context.is_empty());
/// # Ok::<(), vibe_workflow::error::WorkflowErrorCode>(())
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-KIRO-AND-SCHEMAS")]
pub fn preview(files: &[(String, Vec<u8>)]) -> Result<ImportPreview> {
    let mut rows = extract("", files)?;
    rows.finish()?;
    Ok(rows)
}

pub(super) fn held(project: &Project, dir: &Pinned, domain: &str) -> Result<ImportPreview> {
    extract(domain, &held_files(project, dir)?)
}

pub(super) fn extract(domain: &str, files: &[(String, Vec<u8>)]) -> Result<ImportPreview> {
    let mut preview = ImportPreview {
        domain: if domain.is_empty() { "." } else { domain }.into(),
        ..Default::default()
    };
    let mut paths = std::collections::BTreeSet::new();
    for (file, bytes) in files {
        let Some(context) = steering(file) else {
            continue;
        };
        vibe_safefs::split_relative(file).map_err(unsafe_path)?;
        if !paths.insert(file) {
            return Err(Error::InvalidState);
        }
        let path = join(domain, file);
        let digest = sha256(bytes);
        let text = std::str::from_utf8(bytes).map_err(|_| Error::InvalidState)?;
        for (i, body) in text.split_inclusive('\n').enumerate() {
            let n = i + 1;
            let line = body.trim();
            let (id, claim) = identifier(line);
            let mut row = json!({"source_path":path,"locator":format!("{path}:L{n}-L{n}"),"source_id":id,"source_sha256":digest,"body":body});
            if context {
                if !line.is_empty() {
                    row["origin_space"] = json!("steering");
                    preview.context.push(row);
                }
                continue;
            }
            row["origin_space"] = json!("baseline");
            let Some(c) = clause(claim) else {
                row["code"] = json!("unknown");
                preview.diagnostics.push(row);
                continue;
            };
            row["trigger"] = json!(c.trigger);
            row["condition"] = json!(c.condition);
            row["subject"] = json!(c.subject);
            row["response"] = json!(c.response);
            proposal(&mut row, false);
            preview.candidates.push(row);
        }
    }
    sort_rows(&mut preview.context, "source_id");
    sort_rows(&mut preview.diagnostics, "code");
    Ok(preview)
}

pub(super) fn proposal(row: &mut super::import_dialect::Candidate, norm: bool) {
    let title = row["source_id"]
        .as_str()
        .or(row["body"].as_str())
        .map(str::trim);
    let requires = if norm {
        "specification"
    } else {
        "implementation,verification"
    };
    let fields = json!({
        "title":title, "paragraphs":[row["body"].as_str().map(str::trim_end)], "mapping":"unresolved", "target":null, "input":null, "expected_output":null,
        "evidence_for":"unknown", "evidence_against":"unknown", "reflexion":"unknown",
        "status":"spec/done", "requires":requires, "audience":norm.then_some("agent"),
        "action":null, "actionstage":null, "ref":null,
    });
    if let (Some(row), serde_json::Value::Object(fields)) = (row.as_object_mut(), fields) {
        row.extend(fields);
    }
}
