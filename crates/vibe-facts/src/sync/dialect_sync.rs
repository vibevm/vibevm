//! Separate dialect citations from native inputs before either reader interprets them.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#UNIFIED-SPECDOC-IN-DIALECTS");
use super::*;
use crate::scan::RowCapture;
use vibe_core::manifest::{SourceAnchor, dialect_rows};
use vibe_spec::source_policy::PackagePolicyObservation;

type Partition = (
    BTreeSet<String>,
    BTreeMap<String, SpecFact>,
    Vec<RowCapture>,
);
pub(super) fn partition(
    root: &Path,
    target: Option<&Path>,
    policy: &PackagePolicyObservation,
    needed: &BTreeSet<String>,
    registry: &Registry,
) -> Result<Partition, RegistryError> {
    let mut native = needed.clone();
    let mut facts = BTreeMap::new();
    let mut captures = Vec::new();
    if let Some(manifest) = policy.manifest() {
        for (row, source) in dialect_rows(manifest) {
            let mount = format!("{}/", source.mount);
            if !needed.iter().any(|d| d.starts_with(&mount)) {
                continue;
            }
            native.retain(|d| !d.starts_with(&mount));
            let coord = manifest
                .consumer_node()
                .ok_or_else(|| policy.unsupported("missing host sync identity"))?
                .coordinate();
            let owner = format!("spec://{coord}/");
            if registry
                .entries()
                .any(|e| e.origin == FactOrigin::Spec && !e.address.starts_with(&owner))
            {
                return Err(policy
                    .unsupported("host sync citation names another coordinate")
                    .into());
            }
            let rows = policy.source_rows().unwrap_or_default();
            let capture = RowCapture::new(root, target, row, rows, true)?;
            let recipe = vibe_dialect::recipe(&source.dialect, &source.edition)
                .ok_or_else(|| policy.unsupported("unsupported-edition"))?;
            let lowered = recipe.lower(&capture.tree);
            if let Some(err) = lowered
                .diagnostics
                .iter()
                .find(|d| d.severity == vibe_dialect::Severity::Error)
            {
                return Err(RegistryError::SpecParse {
                    path: row.selector().path().into(),
                    line: err.start_line.unwrap_or(1) as usize,
                    message: err.message.clone(),
                });
            }
            let base = match row.anchor() {
                SourceAnchor::Project => root,
                SourceAnchor::Target => {
                    target.ok_or_else(|| policy.unsupported("missing bound target"))?
                }
            };
            for doc in lowered.documents {
                let rel = format!("{mount}{}.xml", doc.path);
                let prefix = crate::address_prefix(&coord, &rel)?;
                if !needed.contains(&vibe_spec::canonical_doc_path(&rel)) {
                    continue;
                }
                let path = base.join(row.selector().path()).join(&doc.source);
                for f in crate::located_dialect_facts(&doc, &prefix, &path) {
                    let prev = facts.insert(
                        f.address.clone(),
                        SpecFact {
                            status: f.status.map(|(stage, state)| FactStatus::new(stage, state)),
                            path: f.source_file,
                            line: f.start_line as usize,
                        },
                    );
                    if prev.is_some() {
                        return Err(RegistryError::Invariant(format!(
                            "duplicate dialect fact {}",
                            f.address
                        )));
                    }
                }
            }
            captures.push(capture);
        }
    }
    Ok((native, facts, captures))
}
