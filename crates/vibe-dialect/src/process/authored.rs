specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-CYCLE");

#[cfg(test)]
mod cases;
mod wire;

use super::gates::{GateDef, GateKind};
use super::{Artifact, ChangeDocument, ChangeDocumentRole, FilePattern, Process, literal};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use vibe_core::manifest::{declarant_path, declarant_path_component, process_name_is_valid};
use wire::{ART, Complaints, GATE, Row, Stage::*};

/// The first staged refusal of an authored definition.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error(
    "{code}: {field} (violates REQ spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-READER ; fix: correct the process file)"
)]
pub struct ProcessFileError {
    pub code: &'static str,
    pub field: String,
}

fn pattern(text: &str) -> Option<FilePattern> {
    if let Some((directory, extension)) = text.split_once("/**/*.") {
        declarant_path(Path::new(directory)).ok()?;
        declarant_path_component(&format!("x.{extension}")).ok()?;
        Some(FilePattern::Tree {
            directory: directory.into(),
            extension: extension.into(),
        })
    } else {
        declarant_path(Path::new(text)).ok().map(literal)
    }
}

fn artifact(row: &Row, native: Option<&[ChangeDocument]>, errors: &mut Complaints) -> Artifact {
    let mut patterns = Vec::new();
    match (row.table.contains_key("patterns"), row.text("role")) {
        (true, None) => {
            for value in row.strings("patterns") {
                if let Some(p) = pattern(value) {
                    patterns.push(p);
                } else {
                    row.fault(errors, Pattern, "patterns");
                }
            }
            if patterns.is_empty() {
                row.fault(errors, Pattern, "patterns");
            }
        }
        (false, Some(role)) => {
            let role = match role {
                "intent" => Some(ChangeDocumentRole::Intent),
                "acceptance" => Some(ChangeDocumentRole::Acceptance),
                "work" => Some(ChangeDocumentRole::Work),
                _ => None,
            };
            if let Some((docs, role)) = native.zip(role) {
                patterns.extend(
                    docs.iter()
                        .filter(|d| d.role == role)
                        .map(|d| literal(&d.path)),
                );
            } else {
                row.fault(errors, Pattern, "role");
            }
        }
        (true, Some(_)) => {
            row.fault(errors, Pattern, "patterns");
            row.fault(errors, Pattern, "role");
        }
        (false, None) => row.fault(errors, Pattern, "patterns"),
    }
    Artifact {
        id: row.text("id").unwrap_or_default().to_owned().into(),
        patterns,
        needs: row.strings("needs").map(|s| s.to_owned().into()).collect(),
    }
}

fn gate(row: &Row, errors: &mut Complaints) -> Option<GateDef> {
    let kind = match row.text("kind") {
        Some("no-open-questions") => GateKind::NoOpenQuestions,
        Some("pins-fresh") => GateKind::PinsFresh,
        Some("non-empty-artifact") => GateKind::NonEmptyArtifact {
            artifact: row
                .text("artifact")
                .or_else(|| {
                    row.fault(errors, Gate, "artifact");
                    None
                })?
                .to_owned()
                .into(),
        },
        Some("review-recorded") => GateKind::ReviewRecorded {
            pattern: row.text("pattern").and_then(pattern).or_else(|| {
                row.fault(errors, Gate, "pattern");
                None
            })?,
        },
        _ => {
            row.fault(errors, Gate, "kind");
            return None;
        }
    };
    Some(GateDef {
        id: row.text("id")?.to_owned().into(),
        kind,
    })
}

/// Parse a process selected by `name`; only native changes supply document rows.
///
/// ```
/// use vibe_dialect::process::authored::parse;
/// assert_eq!(parse("desk", "", None).unwrap_err().field, "schema");
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-SCHEMA"
)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-PATTERNS"
)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-READER"
)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-CYCLE"
)]
pub fn parse(
    name: &str,
    text: &str,
    native: Option<&[ChangeDocument]>,
) -> Result<Process, ProcessFileError> {
    #[allow(deprecated)] // ImDocument retains spans over the original TOML.
    let doc = toml_edit::ImDocument::parse(text.to_owned()).map_err(|e| ProcessFileError {
        code: "syntax",
        field: e
            .span()
            .and_then(|s| text.get(s))
            .filter(|s| !s.is_empty())
            .unwrap_or(e.message())
            .into(),
    })?;
    let root = Row::root(doc.as_table());
    let mut errors = Complaints::default();
    root.check_fields(&mut errors);
    if root.text("name") != Some(name) || !process_name_is_valid(name) {
        root.fault(&mut errors, Syntax, "name");
    }
    match root
        .table
        .get("schema")
        .and_then(toml_edit::Item::as_integer)
    {
        None => root.fault(&mut errors, Syntax, "schema"),
        Some(1) => (),
        Some(_) => root.fault(&mut errors, Epoch, "schema"),
    }
    let arts = root.rows("artifact", ART, &mut errors);
    let gates = root.rows("gate", GATE, &mut errors);
    let mut ids = HashSet::new();
    let mut gate_ids = HashSet::new();
    for (rows, namespace) in [(&arts, &mut ids), (&gates, &mut gate_ids)] {
        for row in rows {
            row.check_fields(&mut errors);
            if let Some(id) = row.text("id")
                && !namespace.insert(id)
            {
                row.fault(&mut errors, Duplicate, "id");
            }
        }
    }
    let mut process = Process {
        name: name.to_owned().into(),
        artifacts: Vec::new(),
        gates: Vec::new(),
    };
    for row in arts {
        if row.strings("needs").any(|id| !ids.contains(id)) {
            row.fault(&mut errors, Reference, "needs");
        }
        process.artifacts.push(artifact(&row, native, &mut errors));
    }
    for row in gates {
        if row.text("kind") == Some("non-empty-artifact")
            && row.text("artifact").is_some_and(|id| !ids.contains(id))
        {
            row.fault(&mut errors, Reference, "artifact");
        }
        process.gates.extend(gate(&row, &mut errors));
    }
    errors.finish()?;
    if let Some(cycle) = cycle_members(&process.artifacts) {
        return Err(ProcessFileError {
            code: "process-cycle",
            field: cycle.join(", "),
        });
    }
    Ok(process)
}

#[derive(Clone, Copy)]
enum Mark {
    Unvisited,
    Active(usize), // Position on the current DFS stack.
    Complete,
}

/// Returns the members of the first cycle in definition order, or `None` for an
/// acyclic process. Artifact ids must be unique and every need must resolve.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-CYCLE"
)]
pub fn cycle_members(artifacts: &[Artifact]) -> Option<Vec<String>> {
    let indices: HashMap<_, _> = artifacts
        .iter()
        .enumerate()
        .map(|(index, artifact)| (artifact.id.as_ref(), index))
        .collect();
    let mut marks = vec![Mark::Unvisited; artifacts.len()];
    let mut stack = Vec::new();
    for root in 0..artifacts.len() {
        if !matches!(marks[root], Mark::Unvisited) {
            continue;
        }
        marks[root] = Mark::Active(0);
        stack.push((root, 0));
        while let Some((vertex, next_edge)) = stack.last_mut() {
            let Some(need) = artifacts[*vertex].needs.get(*next_edge) else {
                marks[*vertex] = Mark::Complete;
                stack.pop();
                continue;
            };
            *next_edge += 1;
            let child = indices[need.as_ref()];
            match marks[child] {
                Mark::Unvisited => {
                    marks[child] = Mark::Active(stack.len());
                    stack.push((child, 0));
                }
                Mark::Active(start) => {
                    let mut cycle: Vec<_> = stack[start..].iter().map(|&(i, _)| i).collect();
                    cycle.sort_unstable();
                    return Some(
                        cycle
                            .into_iter()
                            .map(|i| artifacts[i].id.to_string())
                            .collect(),
                    );
                }
                Mark::Complete => {}
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph(rows: &'static str) -> Vec<Artifact> {
        rows.lines()
            .map(|row| {
                let (id, needs) = row.split_once(':').unwrap();
                Artifact {
                    id: id.into(),
                    patterns: Vec::new(),
                    needs: needs
                        .split(',')
                        .filter(|id| !id.is_empty())
                        .map(Into::into)
                        .collect(),
                }
            })
            .collect()
    }

    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-CYCLE")]
    fn authored_cycle_members_allow_diamond_and_order_back_edge() {
        let mut artifacts = graph("a:b,c\nb:d\nc:d\nd:");
        assert_eq!(cycle_members(&artifacts), None);

        artifacts[3].needs = vec!["a".into()];
        assert_eq!(cycle_members(&artifacts).unwrap(), ["a", "b", "d"]);

        artifacts[3].needs.clear();
        artifacts[2].needs = vec!["c".into()];
        assert_eq!(cycle_members(&artifacts).unwrap(), ["c"]);

        let artifacts = graph("a:c\nb:a\nc:b");
        assert_eq!(cycle_members(&artifacts).unwrap(), ["a", "b", "c"]);
    }
}
