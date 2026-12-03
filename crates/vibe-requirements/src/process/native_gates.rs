specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#GATE-KINDS");

use super::{ProcessError, project_error};
use crate::change::{Freshness, pin_freshness, read_operation_documents};
use vibe_core::manifest::change::{ChangeDelta, ChangeDocumentRole, ChangeManifest, DELTA_FILE};
use vibe_dialect::process::gates::{
    GateDef, GateEvidence, GateKind, GateObservation, PinEvidence, observe,
};
use vibe_safefs::{Pinned, Project};
use vibe_workspace::SelectedWorkspace;

#[derive(serde::Deserialize)]
struct QuestionRow {
    id: String,
    #[serde(rename = "text")]
    _text: String,
    #[serde(rename = "asked_at")]
    _asked_at: String,
    #[serde(rename = "about")]
    _about: Option<String>,
    #[serde(rename = "about_sha256")]
    _about_sha256: Option<String>,
}

fn questions(manifest: &ChangeManifest) -> Result<Vec<(String, bool)>, ProcessError> {
    let Some(value) = manifest.metadata().get("questions") else {
        return Ok(Vec::new());
    };
    let rows = value
        .clone()
        .try_into::<Vec<QuestionRow>>()
        .map_err(|e| project_error(format!("change.toml metadata.questions: {e}")))?;
    let answers: std::collections::HashSet<_> = manifest
        .documents()
        .iter()
        .filter(|doc| doc.role == ChangeDocumentRole::Refinement)
        .map(|doc| doc.path.as_str())
        .collect();
    Ok(rows
        .into_iter()
        .map(|row| {
            let answered = answers.contains(format!("refinements/{}.md", row.id).as_str());
            (row.id, answered)
        })
        .collect())
}

/// Collect question or pin evidence without reading answer, payload or work files.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-088#GATE-KINDS")]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-088#GATES-ARE-READ-ONLY")]
pub(super) fn native_gate(
    _selected: &SelectedWorkspace,
    root: &Project,
    dir: &Pinned,
    manifest: Option<&ChangeManifest>,
    gate: &GateDef,
) -> Result<Option<GateObservation>, ProcessError> {
    let rows;
    let evidence = match (&gate.kind, manifest) {
        (GateKind::NoOpenQuestions, None) => GateEvidence::Questions(None),
        (GateKind::NoOpenQuestions, Some(manifest)) => {
            rows = questions(manifest)?;
            GateEvidence::Questions(Some(&rows))
        }
        (GateKind::PinsFresh, None) => GateEvidence::Pins(PinEvidence::NonNative),
        (GateKind::PinsFresh, Some(manifest)) => {
            match root
                .read_source_bytes_in(dir, DELTA_FILE)
                .map_err(project_error)?
            {
                None => GateEvidence::Pins(PinEvidence::Absent),
                Some(bytes) => {
                    let text = std::str::from_utf8(&bytes)
                        .map_err(|_| project_error(format!("{DELTA_FILE} is not UTF-8")))?;
                    let delta = ChangeDelta::parse_str(text, manifest)?;
                    let ops = delta.operations();
                    if ops.is_empty() {
                        GateEvidence::Pins(PinEvidence::Rows(&[]))
                    } else {
                        let docs = read_operation_documents(root, ops, false)?;
                        rows = ops
                            .iter()
                            .map(|op| {
                                (
                                    op.id.clone(),
                                    pin_freshness(&op.base, docs.section(&op.target))
                                        == Freshness::Fresh,
                                )
                            })
                            .collect();
                        GateEvidence::Pins(PinEvidence::Rows(&rows))
                    }
                }
            }
        }
        (GateKind::NonEmptyArtifact { .. } | GateKind::ReviewRecorded { .. }, _) => {
            return Ok(None);
        }
    };
    Ok(Some(observe(&gate.id, evidence)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::tests::{CHANGE, NATIVE_ID, native, project};
    use std::{fs, path::Path};
    use vibe_core::manifest::{Manifest, change::ChangeContext};
    use vibe_dialect::process::gates::GateStatus::{NotApplicable, Satisfied, Unsatisfied};

    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#GATE-KINDS")]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#GATES-ARE-READ-ONLY")]
    fn native_gate_evidence_distinguishes_absent_empty_and_invalid() {
        let tmp = project("");
        let selected = vibe_workspace::Workspace::discover_selected(tmp.path()).unwrap();
        let root = Project::open(&selected.selected_root).unwrap();
        let node = Manifest::parse_str(&fs::read_to_string(tmp.path().join("vibe.toml")).unwrap())
            .unwrap();
        let ctx = ChangeContext::for_node(&node, ".", None).unwrap();
        let rel = native(&format!("changes/{NATIVE_ID}"));
        let delta = tmp.path().join(&rel).join(DELTA_FILE);
        fs::create_dir_all(delta.parent().unwrap()).unwrap();
        let dir = root
            .dir(&rel.split('/').collect::<Vec<_>>(), false)
            .unwrap();
        let parse = |extra: &str| {
            ChangeManifest::parse_str(&format!("{CHANGE}\n{extra}"), &ctx, Path::new(&rel)).unwrap()
        };
        let run = |kind, manifest| {
            native_gate(
                &selected,
                &root,
                &dir,
                manifest,
                &GateDef {
                    id: "check".into(),
                    kind,
                },
            )
        };
        let check = |kind, manifest, status, detail: &str| {
            let obs = run(kind, manifest).unwrap().unwrap();
            assert_eq!((obs.status, obs.detail.as_str()), (status, detail));
        };
        let empty = parse("");
        let question = r#"[[metadata.questions]]
id="q-1"
text="Why?"
asked_at="2026-12-02T00:00:00Z"
"#;
        let open = parse(question);
        let answered = parse(&format!(
            "{question}\n[[documents]]\nrole='refinement'\npath='refinements/q-1.md'\nnormative=true\ninput=true"
        ));
        let invalid = parse(&question.replace("text=\"Why?\"", "about_sha256=7"));
        use GateKind::{NoOpenQuestions, PinsFresh};
        check(
            NoOpenQuestions,
            None,
            NotApplicable,
            "no native question model",
        );
        check(NoOpenQuestions, Some(&empty), NotApplicable, "no questions");
        check(PinsFresh, None, NotApplicable, "no native delta");
        check(
            PinsFresh,
            Some(&invalid),
            NotApplicable,
            "delta.toml absent",
        );
        fs::write(&delta, "schema=1\n").unwrap();
        check(PinsFresh, Some(&invalid), NotApplicable, "no operations");
        fs::write(&delta, "[[broken").unwrap();
        assert!(run(PinsFresh, Some(&empty)).is_err());
        assert!(run(NoOpenQuestions, Some(&invalid)).is_err());
        check(NoOpenQuestions, Some(&open), Unsatisfied, "unanswered: q-1");
        check(NoOpenQuestions, Some(&answered), Satisfied, "answered: 1");
        let base = "spec://org.fixture/alpha/common/SESSION";
        let add = format!(
            "schema=1\n[[operation]]\nid='op-add'\nclass='add'\ntarget='{base}#NEW'\nparent='{base}'\npayload='payload/new.xml'\nbase='absent'\n"
        );
        fs::write(&delta, &add).unwrap();
        check(PinsFresh, Some(&empty), Satisfied, "fresh: 1");
        // Both removals already have their desired result (their targets are absent).
        let remove =
            |id| format!("[[operation]]\nid='op-{id}'\nclass='remove'\ntarget='{base}#{id}'\n");
        fs::write(
            &delta,
            format!(
                "{add}{}{}base='sha256:{}'\n",
                remove("unknown"),
                remove("stale"),
                "a".repeat(64)
            ),
        )
        .unwrap();
        check(
            PinsFresh,
            Some(&empty),
            Unsatisfied,
            "not fresh: op-unknown, op-stale",
        );
        fs::remove_file(&delta).unwrap();
        fs::create_dir(&delta).unwrap();
        assert!(run(PinsFresh, Some(&empty)).is_err());
        assert!(
            run(
                GateKind::NonEmptyArtifact {
                    artifact: "intent".into()
                },
                Some(&invalid)
            )
            .unwrap()
            .is_none()
        );
    }
}
