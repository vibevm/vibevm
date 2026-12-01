specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-REPORT");

use super::{SavedChangeError, read_saved_change};
use vibe_core::manifest::change::{CHANGES_DIR, ChangeDocumentRole, ChangeId};
use vibe_safefs::Project;
use vibe_workspace::SelectedWorkspace;

pub const CHANGE_REPORT_PROTOCOL: &str = "vibe-change-report/1";
pub const CHANGE_LIST_PROTOCOL: &str = "vibe-change-list/1";

/// Authored intent and work in one selected node, without a completion verdict.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ChangeReport {
    pub protocol: &'static str,
    pub id: String,
    pub title: String,
    pub slug: String,
    pub selected_node: String,
    pub intent_digest: String,
    pub work_digest: String,
    pub documents: Vec<ChangeDocumentRow>,
    pub work: Vec<ChangeWorkRow>,
    pub origins: Vec<super::ChangeOriginRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ChangeDocumentRow {
    pub role: &'static str,
    pub path: String,
    pub normative: bool,
    pub input: bool,
    pub present: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ChangeWorkRow {
    pub id: String,
    pub predecessors: Vec<String>,
    pub needs: Vec<ChangeNeedRow>,
    pub touches: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ChangeNeedRow {
    pub kind: &'static str,
    pub target: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ChangeList {
    pub protocol: &'static str,
    pub changes: Vec<ChangeListRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ChangeListRow {
    pub id: String,
    pub title: Option<String>,
    pub valid: bool,
}

/// Report digests over retained inputs and observe each declared path for presence.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-REPORT")]
pub fn change_report(
    selected: &SelectedWorkspace,
    id: &str,
) -> Result<ChangeReport, SavedChangeError> {
    let saved = read_saved_change(
        &selected.selected_root,
        selected.selected.as_str(),
        None,
        id,
    )?;
    let analysis = saved.identity_analysis()?;
    let manifest = &saved.manifest;
    let project = Project::open(&selected.selected_root)
        .map_err(|_| SavedChangeError::Unavailable("held selected node"))?;
    let documents = manifest
        .documents()
        .iter()
        .map(|doc| {
            let path = vibe_core::machine_json_path(&manifest.directory().join(&doc.path));
            ChangeDocumentRow {
                role: match doc.role {
                    ChangeDocumentRole::Intent => "intent",
                    ChangeDocumentRole::Refinement => "refinement",
                    ChangeDocumentRole::Acceptance => "acceptance",
                    ChangeDocumentRole::Work => "work",
                    ChangeDocumentRole::Closure => "closure",
                },
                path: doc.path.clone(),
                normative: doc.normative,
                input: doc.input,
                present: matches!(project.read_source_bytes(&path), Ok(Some(_))),
            }
        })
        .collect();
    let work = analysis
        .graph
        .items()
        .map(|item| ChangeWorkRow {
            id: item.id.clone(),
            predecessors: item.predecessors.clone(),
            needs: item
                .needs
                .iter()
                .map(|need| ChangeNeedRow {
                    kind: need.kind.as_str(),
                    target: need.target.clone(),
                })
                .collect(),
            touches: item.touches.clone(),
        })
        .collect();
    Ok(ChangeReport {
        protocol: CHANGE_REPORT_PROTOCOL,
        id: manifest.id().as_str().to_string(),
        title: manifest.title().to_string(),
        slug: manifest.slug().to_string(),
        selected_node: manifest.selected_node().to_string(),
        intent_digest: analysis.intent.digest().to_string(),
        work_digest: analysis.work.digest().to_string(),
        documents,
        work,
        origins: super::drift::origin_rows(selected, manifest)?,
    })
}

/// List change IDs, retaining unreadable entries without inferring a title.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-REPORT")]
pub fn list_changes(selected: &SelectedWorkspace) -> Result<ChangeList, SavedChangeError> {
    let unavailable = |_| SavedChangeError::Unavailable("changes directory");
    let project = Project::open(&selected.selected_root).map_err(unavailable)?;
    let mut owned: Vec<String> = vibe_core::layout::current_specs_root()
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    owned.push(CHANGES_DIR.to_string());
    let parts: Vec<&str> = owned.iter().map(String::as_str).collect();
    let mut changes = Vec::new();
    if let Some(dir) = project.dir_if_present(&parts).map_err(unavailable)? {
        for id in project.child_names(&dir).map_err(unavailable)? {
            if ChangeId::parse(&id).is_err() {
                continue;
            }
            let title = read_saved_change(
                &selected.selected_root,
                selected.selected.as_str(),
                None,
                &id,
            )
            .ok()
            .map(|saved| saved.manifest.title().to_string());
            changes.push(ChangeListRow {
                id,
                valid: title.is_some(),
                title,
            });
        }
        changes.sort_by(|a, b| a.id.cmp(&b.id));
    }
    Ok(ChangeList {
        protocol: CHANGE_LIST_PROTOCOL,
        changes,
    })
}
