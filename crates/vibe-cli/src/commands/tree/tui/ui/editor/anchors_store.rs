#![deny(unsafe_code)]
//! Schema 1 uses character columns and lengths. Session IDs never leave the editor.
use super::{
    anchors::{AnchorId, AnchorSet, Bias, Unit},
    anchors_l2_l3::{
        AnchorFingerprint, FpCtx, MarkStore, ResolvedAnchor, compute_fingerprint, resolve_l3,
    },
};
use ropey::Rope;
use std::ops::Range;
use vibe_wt::{
    WtError, WtResult,
    marks::{
        AnchorBias, AnchorFingerprint as StoredFingerprint, DocKey, MarkId, PersistentMarkStore,
        StoredMarkRecord,
    },
};

impl MarkStore for PersistentMarkStore {
    type Record = StoredMarkRecord;
    type DocKey = DocKey;
    type Id = MarkId;
    type Error = WtError;

    fn put(&self, mut record: StoredMarkRecord) -> WtResult<()> {
        record.fingerprint.snippet = None;
        record.fingerprint.struct_path.clear();
        PersistentMarkStore::put(self, record).map(|_| ())
    }

    fn list(&self, doc: &DocKey) -> WtResult<Vec<StoredMarkRecord>> {
        PersistentMarkStore::list(self, doc)
    }

    fn remove(&self, id: &MarkId) -> WtResult<()> {
        PersistentMarkStore::remove(self, id).map(|_| ())
    }
}

impl From<Bias> for AnchorBias {
    fn from(value: Bias) -> Self {
        match value {
            Bias::Left => Self::Left,
            Bias::Right => Self::Right,
        }
    }
}
impl From<AnchorBias> for Bias {
    fn from(value: AnchorBias) -> Self {
        match value {
            AnchorBias::Left => Self::Left,
            AnchorBias::Right => Self::Right,
        }
    }
}

/// Do not persist snippets or structural labels, even for ordinary file names.
pub(crate) fn stored_fingerprint(
    text: &Rope,
    range: Range<usize>,
    unit: Unit,
    bias: (Bias, Bias),
) -> StoredFingerprint {
    let chars = |p: usize| match unit {
        Unit::Bytes => text.byte_to_char(p.min(text.len_bytes())),
        Unit::Chars => p,
    };
    let fp = compute_fingerprint(
        chars(range.start)..chars(range.end),
        Unit::Chars,
        bias,
        text,
        &FpCtx::default(),
    );
    StoredFingerprint {
        line_hint: fp.line_hint,
        col_hint: fp.col_hint,
        line_hash: fp.line_hash,
        before_hash: fp.before_hash,
        after_hash: fp.after_hash,
        file_sha256: fp.file_sha256,
        bias: fp.bias.into(),
        end_bias: Some(fp.end_bias.into()),
        range_len: fp.range_len,
        snippet: None,
        struct_path: String::new(),
        git_blob: None,
    }
}

impl From<&StoredFingerprint> for AnchorFingerprint {
    fn from(fp: &StoredFingerprint) -> Self {
        Self {
            line_hint: fp.line_hint,
            col_hint: fp.col_hint,
            line_hash: fp.line_hash,
            before_hash: fp.before_hash,
            after_hash: fp.after_hash,
            file_sha256: fp.file_sha256,
            bias: fp.bias.into(),
            end_bias: fp.end_bias.unwrap_or(fp.bias).into(),
            range_len: fp.range_len,
            unit: Unit::Chars,
            snippet: None,
            struct_path: String::new(),
            git_blob: fp.git_blob.clone(),
        }
    }
}

pub(crate) struct RestoredMark {
    pub record: StoredMarkRecord,
    pub resolution: ResolvedAnchor,
    pub handle: Option<AnchorId>,
    /// Call update_fingerprint only after accepting the reopened document.
    pub refresh: Option<StoredFingerprint>,
}

/// Return spans in the requested live unit. Never promote guesses to live marks.
pub(crate) fn restore_marks(
    store: &PersistentMarkStore,
    key: &DocKey,
    current: &Rope,
    base: Option<&Rope>,
    unit: Unit,
    anchors: &mut AnchorSet,
) -> WtResult<Vec<RestoredMark>> {
    use ResolvedAnchor::*;
    let previous = |_: &[u8; 32], _: Option<&str>| base.cloned();
    let live = |r: Range<usize>| match unit {
        Unit::Bytes => current.char_to_byte(r.start)..current.char_to_byte(r.end),
        Unit::Chars => r,
    };
    Ok(MarkStore::list(store, key)?
        .into_iter()
        .map(|record| {
            let fp = AnchorFingerprint::from(&record.fingerprint);
            let bias = (fp.bias, fp.end_bias);
            let resolution = match resolve_l3(&fp, current, Some(&previous), None) {
                Exact(r) => Exact(live(r)),
                Shifted(r) => Shifted(live(r)),
                Uncertain(r) => Uncertain(live(r)),
                lost @ Lost { .. } => lost,
            };
            let handle = match &resolution {
                Exact(r) | Shifted(r) => Some(anchors.insert(r.clone(), unit, bias)),
                _ => None,
            };
            let refresh = match &resolution {
                Shifted(r) => Some(stored_fingerprint(current, r.clone(), unit, bias)),
                _ => None,
            };
            RestoredMark {
                record,
                resolution,
                handle,
                refresh,
            }
        })
        .collect())
}

pub(crate) fn rename_doc_marks(
    store: &PersistentMarkStore,
    old: &DocKey,
    new: &DocKey,
) -> WtResult<usize> {
    store.rename_doc(old, new)
}
