//! Strict legacy import. Never write back to the original snapshot.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-INTEGRATION");
use super::{FamilyDocument, FamilyStore, invalid, inventory, lock, *};
use crate::{WtError, WtResult};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    path::Path,
};

pub(super) fn upgrade_v1_to_v2(
    doc: &mut FamilyDocument,
    common_dir: Option<&Path>,
) -> WtResult<bool> {
    if doc.schema == FAMILY_SCHEMA_VERSION {
        return Ok(false);
    }
    if doc.schema != 1 {
        return Err(invalid("unsupported family schema"));
    }
    let live = common_dir.filter(|c| c.join("HEAD").is_file());
    let inv = live.map(inventory::read_readonly).transpose()?;
    let mut heads = BTreeMap::new();
    if let Some(common) = live {
        let mut args = inventory::READONLY_NO_NET_GIT_PREFIX.to_vec();
        args.extend([
            "--git-dir=.",
            "for-each-ref",
            "--format=%(refname:short)\t%(objectname)",
            "refs/heads",
        ]);
        let out = crate::run_git(
            common,
            &args,
            &[("GIT_OPTIONAL_LOCKS", std::ffi::OsStr::new("0"))],
            None,
        )?;
        if !out.success {
            return Err(invalid("cannot enumerate local heads"));
        }
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let (name, oid) = line
                .split_once('\t')
                .ok_or_else(|| invalid("malformed local head"))?;
            if !is_valid_hex_oid(oid) {
                return Err(invalid("invalid local head OID"));
            }
            heads.insert(name.to_owned(), oid.to_owned());
        }
    }
    for (id, n) in &doc.nodes {
        let (attachment, cursor) = if let Some(inv) = &inv {
            inv.get(&n.git_id)
                .map(inventory::observed)
                .unwrap_or((PlaceAttachment::Missing, None))
        } else if let Some(branch) = &n.branch {
            (
                PlaceAttachment::Attached {
                    branch: branch.clone(),
                },
                Some(HeadCursor {
                    head_oid: None,
                    attached_branch: Some(branch.clone()),
                    reflog_tip_entry: None,
                }),
            )
        } else {
            (PlaceAttachment::Detached { oid: None }, None)
        };
        let mut place = PlaceRecord::from_node(n, attachment, cursor);
        if let Some(w) = inv.as_ref().and_then(|i| i.get(&n.git_id)) {
            place.path.clone_from(&w.path);
        }
        if let Some(b) = place.attachment.attached_branch() {
            let tip = heads
                .get(b)
                .cloned()
                .or_else(|| place.head_cursor.as_ref().and_then(|c| c.head_oid.clone()));
            let mut branch = BranchRecord::observed(
                local_branch_ref(b),
                tip,
                BranchHome::Active {
                    place_id: id.clone(),
                },
                place.created_at_ms,
            );
            if matches!(
                place.transfer_mode,
                TransferMode::DirtyCopy | TransferMode::CommitsOnly
            ) && let Some(oid) = place
                .created_from_oid
                .as_ref()
                .filter(|o| is_valid_hex_oid(o))
            {
                branch.fork_frontier.push(oid.clone());
                branch.fork_confidence = ForkConfidence::Recorded;
            }
            doc.branches.insert(branch.full_ref.clone(), branch);
        }
        doc.places.insert(id.clone(), place);
    }
    for (name, oid) in heads {
        let key = local_branch_ref(&name);
        doc.branches
            .entry(key.clone())
            .or_insert_with(|| BranchRecord::observed(key, Some(oid), BranchHome::Shelved, 0));
    }
    doc.schema = FAMILY_SCHEMA_VERSION;
    doc.sync_legacy_nodes();
    doc.validate()?;
    Ok(true)
}
pub(super) fn write_v1_backup_once(common: &Path, bytes: &[u8]) -> WtResult<()> {
    let dir = common.join("vwt");
    if !lock::check(&dir, true)? {
        fs::create_dir(&dir).map_err(|e| WtError::io(&dir, e))?;
    }
    let path = dir.join("family.v1.bak.json");
    if lock::check(&path, false)? {
        return Ok(());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(&dir).map_err(|e| WtError::io(&dir, e))?;
    tmp.write_all(bytes)
        .and_then(|_| tmp.as_file().sync_all())
        .map_err(|e| WtError::io(&path, e))?;
    tmp.persist_noclobber(&path)
        .map_err(|e| WtError::io(&path, e.error))?;
    lock::sync_dir(&dir)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyV1WriterDocument {
    schema: u32,
    revision: u64,
    prev_sha256: Option<String>,
    next_id: u64,
    #[serde(deserialize_with = "super::validate::unique_map")]
    nodes: BTreeMap<String, FamilyNode>,
    #[serde(deserialize_with = "super::validate::unique_map")]
    pending: BTreeMap<String, PendingOp>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyV1ShadowEnvelope {
    _projection: serde_json::Value,
    #[serde(flatten)]
    doc: LegacyV1WriterDocument,
}
/// A frozen schema-1 writer rejects newer snapshots before writing.
/// ```
/// assert!(vibe_wt::family::reject_v1_writer_on_snapshot(br#"{"schema":2}"#).is_err());
/// ```
pub fn reject_v1_writer_on_snapshot(bytes: &[u8]) -> WtResult<()> {
    let doc: LegacyV1WriterDocument = match serde_json::from_slice(bytes) {
        Ok(d) => d,
        Err(_) => {
            serde_json::from_slice::<LegacyV1ShadowEnvelope>(bytes)
                .map_err(|e| invalid(e.to_string()))?
                .doc
        }
    };
    if doc.schema != 1 {
        return Err(invalid("unsupported family schema"));
    }
    FamilyDocument {
        schema: doc.schema,
        revision: doc.revision,
        prev_sha256: doc.prev_sha256,
        next_id: doc.next_id,
        nodes: doc.nodes,
        pending: doc.pending,
        places: BTreeMap::new(),
        branches: BTreeMap::new(),
    }
    .validate()
}
pub(super) const MAX_BYTES: usize = 1_048_576;

// V2 indexes both physical places and their legacy node projections.
pub(super) const MAX_V2_BYTES: usize = 3 * 1_048_576;

pub(super) fn check_size(size: usize) -> WtResult<()> {
    if size > MAX_V2_BYTES {
        return Err(invalid("family.json exceeds the 3 MiB limit"));
    }
    Ok(())
}

pub(super) fn read_snapshot(path: &Path, limit: usize) -> WtResult<Vec<u8>> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    let io = |e| WtError::io(path, e);
    let file = options.open(path).map_err(io)?;
    let meta = file.metadata().map_err(io)?;
    if !meta.is_file() || vibe_reflink::is_symlink_or_junction(&meta) {
        return Err(invalid("family.json is not an ordinary file"));
    }
    #[cfg(windows)]
    if std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x400 != 0 {
        return Err(invalid("family.json is a reparse point"));
    }
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    if bytes.len() > limit {
        return Err(invalid(if limit == MAX_BYTES {
            "family.json exceeds the 1 MiB limit"
        } else {
            "family shadow exceeds size limit"
        }));
    }
    Ok(bytes)
}

pub(super) fn validate_persisted(doc: &FamilyDocument) -> WtResult<()> {
    if doc.revision == 0 {
        return Err(invalid("persisted zero revision"));
    }
    doc.validate()
}
impl FamilyStore {
    pub(super) fn legacy(&self) -> WtResult<Option<(FamilyDocument, Vec<u8>)>> {
        let parent = self.common.join("vwt");
        let path = parent.join("family.json");
        if !lock::check(&parent, true)? || !lock::check(&path, false)? {
            return Ok(None);
        }
        let bytes = read_snapshot(&path, MAX_BYTES)?;
        let doc = serde_json::from_slice(&bytes)
            .map_err(|e| invalid(format!("invalid family.json: {e}")))?;
        validate_persisted(&doc)?;
        Ok(Some((doc, bytes)))
    }
    pub(super) fn migrate(&self, db: &mut jsonslug::Store) -> WtResult<()> {
        if !super::backend::marked(db)?
            && let Some((mut doc, raw)) = self.legacy()?
        {
            if upgrade_v1_to_v2(&mut doc, Some(&self.common))? {
                write_v1_backup_once(&self.common, &raw)?;
            }
            let bytes = serde_json::to_vec(&doc).map_err(|e| invalid(e.to_string()))?;
            check_size(bytes.len())?;
            let revision = super::backend::initialize(db, &bytes)?;
            let _ = db.project(revision, "family.json", false);
        }
        Ok(())
    }
}
