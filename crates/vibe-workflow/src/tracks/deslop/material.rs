//! Bounded candidate intake from the selected session, never consumer-supplied host paths.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-TRINITY-DCE-DSE-DTE");
use super::*;
use crate::{
    decision::DetachedProof,
    model::{CandidateDisposition, OptimizationPass},
    trust::TrustStore,
};
use serde::Deserialize;
use vibe_safefs::{Pinned, path_identity_key, split_relative};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Member {
    pub id: String,
    pub pass: OptimizationPass,
    pub disposition: CandidateDisposition,
    pub evidence: Vec<String>,
    pub successor: Option<String>,
    pub witness: Option<String>,
    pub retirement_reason: Option<String>,
    pub retained_promise: Option<String>,
}
// Both the immutable digest and its exact portable store name are authenticated.
fn image_ref<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Blob {
        path: String,
        sha256: String,
    }
    Option::<Blob>::deserialize(d)?
        .map(|b| {
            if b.path == format!("materials/{}", b.sha256) {
                Ok(b.sha256)
            } else {
                Err(serde::de::Error::custom("blob path must match its digest"))
            }
        })
        .transpose()
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Row {
    pub path: String,
    #[serde(deserialize_with = "image_ref")]
    pub before: Option<String>,
    #[serde(deserialize_with = "image_ref")]
    pub after: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Fold {
    pub change: String,
    pub files: Vec<Row>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DeslopEffect {
    schema: u32,
    step_id: String,
    base_revision: String,
    domain: String,
    pub write_area: Vec<String>,
    pub members: Vec<Member>,
    author_attestation: DetachedProof,
    pub fold: Fold,
    pub cleanup: Vec<Row>,
}
fn read(p: &Project, dir: &Pinned, name: &str, budget: &mut usize) -> R<Vec<u8>> {
    let b = safe(p.read_file_bounded_in(dir, name, *budget))?.ok_or(InvalidState)?;
    *budget -= b.len();
    Ok(b)
}
pub(super) fn path(s: &str) -> R<()> {
    safe(split_relative(s))?;
    require(
        !s.split('/')
            .any(|p| matches!(vibe_safefs::identity_key(p).as_str(), ".git" | ".vibe")),
    )
}
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-TRINITY-DCE-DSE-DTE"
)]
pub(super) fn load(
    p: &Project,
    store: &Project,
    root: &str,
    w: &Workflow,
    bundle: &mut Bundle,
) -> R<(DeslopEffect, Bundle)> {
    let mut dir = safe(store.root_dir())?;
    for c in root.split('/').chain(["materials"]) {
        crate::portable::check_alias(store, &dir, c).map_err(|e| e.code)?;
        dir = safe(dir.open_child(c))?;
    }
    let mut budget = 4 << 20;
    let raw = read(store, &dir, "candidate.json", &mut budget)?;
    let e: DeslopEffect = safe(serde_json::from_slice(&raw))?;
    require(
        e.schema == 1
            && e.step_id == w.step_id
            && e.base_revision == w.base_revision
            && !e.domain.trim().is_empty()
            && (1..=256).contains(&e.members.len())
            && !e.write_area.is_empty(),
    )?;
    let mut unsigned: Value = safe(serde_json::from_slice(&raw))?;
    unsigned
        .as_object_mut()
        .ok_or(InvalidState)?
        .remove("author_attestation");
    let frame = json!([
        "deslop-author-v1",
        safe(p.identity_token())?,
        w.session_id,
        unsigned
    ]);
    TrustStore::load()?.verify_frame(
        &safe(serde_json::to_vec(&frame))?,
        &e.author_attestation.signer_id,
        &e.author_attestation.signature_hex,
    )?;
    let mut ids = BTreeSet::new();
    let mut refs = BTreeSet::new();
    for m in &e.members {
        require(!m.id.is_empty() && ids.insert(&m.id) && !m.evidence.is_empty())?;
        refs.extend(&m.evidence);
    }
    for a in &e.write_area {
        path(a)?;
    }
    for rows in [&e.fold.files, &e.cleanup] {
        let mut paths = BTreeSet::new();
        for row in rows {
            path(&row.path)?;
            require(paths.insert(path_identity_key(&row.path)) && row.before != row.after)?;
            refs.extend(row.before.iter().chain(&row.after));
        }
    }
    let mut names: BTreeSet<_> = safe(store.child_names_bounded(&dir, 1024))?
        .into_iter()
        .collect();
    require(names.remove("candidate.json"))?;
    let mut blobs = Bundle::new();
    for hash in refs {
        require(
            hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit()) && names.remove(hash),
        )?;
        let bytes = read(store, &dir, hash, &mut budget)?;
        require(sha256(&bytes) == *hash)?;
        blobs.insert(hash.clone(), bytes);
    }
    require(
        names.is_empty() && p.original_ancestry_matches() && store.original_ancestry_matches(),
    )?;
    bundle.retain(|k, _| !k.starts_with("evidence/deslop/"));
    for (hash, b) in &blobs {
        bundle.insert(format!("evidence/deslop/{hash}"), b.clone());
    }
    bundle.insert("evidence/deslop/candidate.json".into(), raw);
    Ok((e, blobs))
}
