//! Portable non-normative links for a selected cohort.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-R-BROWNFIELD-RECOVERY");
use super::{Error, Import, InvalidState, Result, invalid, sha256, unsafe_path};
use crate::{decision::ArtifactDigest, tracks::import_dialect::promotion::read};
use vibe_requirements::change::ChangeModel;
use vibe_safefs::Project;
/// The selected non-normative witness is content-addressed. Work DAG edges are resolved
/// over all declared work documents before any write, including the collision case.
pub(crate) fn work(
    choice: &Import,
    p: &Project,
    model: &ChangeModel,
    stage: bool,
) -> Result<Vec<ArtifactDigest>> {
    use vibe_core::manifest::change::{ChangeDocumentRole, WorkGraph};
    let dir = format!("vibevm/vibespecs/changes/{}", model.id);
    let side = crate::state::canonical(&choice.row["sidecar"]).map_err(|e| e.code)?;
    let hash = sha256(&side);
    let name = format!("sidecar-{hash}.json");
    let path = format!("{dir}/observations/{name}");
    let mut docs = Vec::new();
    for doc in model
        .manifest
        .documents()
        .iter()
        .filter(|d| d.role == ChangeDocumentRole::Work)
    {
        if doc.normative || !doc.input {
            return Err(InvalidState);
        }
        let path = format!("{dir}/{}", doc.path);
        docs.push((
            path.clone(),
            String::from_utf8(read(p, &path)?).map_err(invalid)?,
        ));
    }
    let declare = docs.is_empty();
    if declare {
        let file = format!("{dir}/work.toml");
        let prior = p
            .read_source_bytes(&file)
            .map_err(unsafe_path)?
            .unwrap_or_else(|| b"schema=1\n".to_vec());
        docs.push((file, String::from_utf8(prior).map_err(invalid)?));
    }
    let graph = WorkGraph::parse_documents(&docs.iter().map(|d| d.1.as_str()).collect::<Vec<_>>())
        .map_err(invalid)?;
    let mut id = "work-observe".to_owned();
    if graph
        .item(&id)
        .is_some_and(|item| item.touches.as_slice() != std::slice::from_ref(&path))
    {
        id = format!("work-observe-{}", &hash[..40]);
    }
    let item = graph.item(&id);
    if item.is_some_and(|i| i.touches.as_slice() != std::slice::from_ref(&path))
        || !stage && (declare || item.is_none())
    {
        return Err(InvalidState);
    }
    let prior = p.read_source_bytes(&path).map_err(unsafe_path)?;
    if prior.as_ref().is_some_and(|b| b != &side) || !stage && prior.is_none() {
        return Err(InvalidState);
    }
    if stage {
        if prior.is_none() {
            let obs = p
                .dir(
                    &["vibevm", "vibespecs", "changes", &model.id, "observations"],
                    true,
                )
                .map_err(unsafe_path)?;
            match obs.bootstrap_create_file(&name) {
                Ok(mut handle) => {
                    handle.write_bytes(&side).map_err(unsafe_path)?;
                    if !handle.matches_child(&obs, &name).map_err(unsafe_path)? {
                        return Err(Error::UnsafePath);
                    }
                }
                Err(vibe_safefs::BootstrapCreateError::Occupied) if read(p, &path)? == side => (),
                Err(_) => return Err(InvalidState),
            }
        }
        if item.is_none() {
            docs[0]
                .1
                .push_str(&format!("\n[[items]]\nid={id:?}\ntouches=[{path:?}]\n"));
            p.write_atomic(&docs[0].0, docs[0].1.as_bytes())
                .map_err(unsafe_path)?;
        }
        if declare {
            let file = format!("{dir}/change.toml");
            let mut bytes = read(p, &file)?;
            bytes.extend_from_slice(
                b"\n[[documents]]\nrole='work'\npath='work.toml'\nnormative=false\ninput=true\n",
            );
            p.write_atomic(&file, &bytes).map_err(unsafe_path)?;
        }
    }
    for (name, body) in [
        ("intent.md", choice.title.clone()),
        (
            "acceptance.md",
            choice.row["paragraphs"][0]
                .as_str()
                .ok_or(InvalidState)?
                .into(),
        ),
    ] {
        let file = format!("{dir}/{name}");
        let bytes = format!("{body}\n").into_bytes();
        if stage {
            p.write_atomic(&file, &bytes).map_err(unsafe_path)?;
        } else if read(p, &file)? != bytes {
            return Err(InvalidState);
        }
    }
    let mut bindings = vec![ArtifactDigest { path, sha256: hash }];
    bindings.extend(docs.into_iter().map(|(path, text)| ArtifactDigest {
        path,
        sha256: sha256(text.as_bytes()),
    }));
    Ok(bindings)
}
