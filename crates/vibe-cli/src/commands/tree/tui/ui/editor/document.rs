#![deny(unsafe_code)]

use std::{ops::Range, path::PathBuf, sync::Arc};

use ropey::Rope;
use sha2::{Digest, Sha256};

use super::{
    EditDelta,
    encoding::{EncodeError, EncodingInfo, Eol, decode_bytes, encode_text},
    selection::SelectionSet,
    undo::{UndoEntry, UndoStack},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum HistoryOpKind {
    Delete,
    Rename,
    Move,
    Copy,
    Extract,
    ExternalEditor,
    Shell,
    Create,
    Chmod,
    Link,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum HistoryEvent {
    Opened {
        path: Option<PathBuf>,
        sha256: [u8; 32],
        bytes: Option<Arc<[u8]>>,
    },
    Saved {
        path: Option<PathBuf>,
        sha256: [u8; 32],
        bytes: Option<Arc<[u8]>>,
    },
    ExternalChange {
        path: Option<PathBuf>,
        sha256: [u8; 32],
        bytes: Option<Arc<[u8]>>,
    },
    PreExternalOp {
        op: HistoryOpKind,
        dst: Option<PathBuf>,
        op_id: Option<String>,
        path: Option<PathBuf>,
        label: String,
    },
    OpOutcome {
        op: HistoryOpKind,
        path: Option<PathBuf>,
        dst: Option<PathBuf>,
        op_id: String,
        committed: bool,
    },
}
#[derive(Debug, Default)]
pub(crate) struct DeletePreflight {
    pub total_files: usize,
    pub excluded_secrets: Vec<PathBuf>,
    pub excluded_too_large: Vec<PathBuf>,
    pub excluded_gitignored: Vec<PathBuf>,
    pub skipped_symlinks: usize,
    /// Exclusions beyond the per-category preview caps.
    pub omitted: usize,
}
impl DeletePreflight {
    pub fn has_exclusions(&self) -> bool {
        self.excluded_total() != 0
    }
    pub fn excluded_total(&self) -> usize {
        self.excluded_secrets.len()
            + self.excluded_too_large.len()
            + self.excluded_gitignored.len()
            + self.skipped_symlinks
            + self.omitted
    }
}
#[derive(Debug, Default)]
pub(crate) struct PreDeleteReport {
    pub op_id: String,
    pub saved_files: usize,
    pub excluded_secrets: usize,
    pub excluded_too_large: usize,
    pub excluded_gitignored: usize,
    pub restore_command: Option<String>,
}

pub(crate) trait HistorySink: Send + Sync {
    fn record(&self, event: HistoryEvent);
    fn preflight_delete(&self, _paths: &[PathBuf]) -> DeletePreflight {
        DeletePreflight::default()
    }
    fn capture_before_delete(&self, _paths: &[PathBuf]) -> Result<PreDeleteReport, String> {
        Ok(PreDeleteReport::default())
    }
    fn capture_before_delete_cancellable(
        &self,
        paths: &[PathBuf],
        _cancel: &std::sync::atomic::AtomicBool,
        _on_progress: &(dyn Fn(usize, usize) + Send + Sync),
    ) -> Result<PreDeleteReport, String> {
        self.capture_before_delete(paths)
    }
    fn flush(&self) {}
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct NoopHistorySink;

impl HistorySink for NoopHistorySink {
    fn record(&self, _event: HistoryEvent) {}
}

/// Coordinates are relative to the version immediately before each splice.
#[derive(Clone, Debug)]
pub(crate) struct SpliceRecord {
    undo_of: Option<u64>,
    pub(crate) version: u64,
    pub(crate) start_byte: usize,
    pub(crate) old_end_byte: usize,
    pub(crate) new_end_byte: usize,
    pub(crate) start_char: usize,
    pub(crate) old_end_char: usize,
    pub(crate) new_end_char: usize,
    pub(crate) inserted: std::sync::Arc<str>,
}

pub(crate) struct TextDocument {
    journal: Option<Vec<SpliceRecord>>,
    rope: Rope,
    path: Option<PathBuf>,
    encoding: EncodingInfo,
    eol: Eol,
    saved_eol: Eol,
    undo: UndoStack,
    version: u64,
}

impl TextDocument {
    pub(crate) fn from_str(text: &str, path: Option<PathBuf>) -> Self {
        Self::from_bytes(text.as_bytes(), path)
    }

    pub(crate) fn with_undo_limit(text: &str, path: Option<PathBuf>, max_entries: usize) -> Self {
        Self {
            undo: UndoStack::new(max_entries),
            ..Self::from_str(text, path)
        }
    }

    /// The caller already decoded this text; preserve every line ending.
    pub(crate) fn from_verbatim_str(text: &str, path: Option<PathBuf>, max_entries: usize) -> Self {
        let eol = if text.contains('\r') {
            Eol::Mixed
        } else {
            Eol::Lf
        };
        Self {
            rope: Rope::from_str(text),
            journal: path.is_some().then(Vec::new),
            path,
            encoding: EncodingInfo {
                encoding: encoding_rs::UTF_8,
                has_bom: false,
                roundtrip_lossy: false,
            },
            eol,
            saved_eol: eol,
            undo: UndoStack::new(max_entries),
            version: 0,
        }
    }

    pub(crate) fn from_bytes(raw: &[u8], path: Option<PathBuf>) -> Self {
        let (text, encoding, eol) = decode_bytes(raw);
        Self {
            rope: Rope::from_str(&text),
            journal: path.is_some().then(Vec::new),
            path,
            encoding,
            eol,
            saved_eol: eol,
            undo: UndoStack::default(),
            version: 0,
        }
    }

    /// File-backed editors opt in at construction; embedded buffers can opt in separately.
    pub(crate) fn set_splice_journal(&mut self, enabled: bool) {
        if enabled != self.journal.is_some() {
            self.journal = enabled.then(Vec::new);
        }
    }

    pub(crate) fn splice_records_since(&self, since_version: u64) -> Option<&[SpliceRecord]> {
        let records = self.journal.as_ref()?;
        let recent = &records[records.partition_point(|r| r.version <= since_version)..];
        (self.version.checked_sub(since_version)? == recent.len() as u64).then_some(recent)
    }

    pub(crate) fn splice_undo_of(&self, splice_version: u64) -> Option<u64> {
        self.journal
            .as_ref()?
            .iter()
            .find(|r| r.version == splice_version)?
            .undo_of
    }

    pub(crate) fn edits_since(&self, since_version: u64) -> Option<Vec<super::anchors::Edit<'_>>> {
        Some(
            self.splice_records_since(since_version)?
                .iter()
                .map(|rec| super::anchors::Edit {
                    undo_of: rec.undo_of,
                    ..super::anchors::Edit::new(rec)
                })
                .collect(),
        )
    }

    pub(crate) fn rope(&self) -> &Rope {
        &self.rope
    }
    pub(crate) fn path(&self) -> Option<&PathBuf> {
        self.path.as_ref()
    }
    pub(crate) fn eol(&self) -> Eol {
        self.eol
    }
    pub(crate) fn set_eol(&mut self, eol: Eol) {
        if self.eol != eol {
            self.eol = eol;
            self.version += 1;
        }
    }
    pub(crate) fn encoding(&self) -> EncodingInfo {
        self.encoding
    }
    pub(crate) fn version(&self) -> u64 {
        self.version
    }
    pub(crate) fn dirty(&self) -> bool {
        !self.undo.is_at_saved() || self.eol != self.saved_eol
    }
    pub(crate) fn len_lines(&self) -> usize {
        self.rope.len_lines()
    }
    pub(crate) fn len_chars(&self) -> usize {
        self.rope.len_chars()
    }

    pub(crate) fn line_text(&self, line: usize) -> String {
        let Some(slice) = self.rope.get_line(line) else {
            return String::new();
        };
        let mut text = slice.to_string();
        if text.ends_with('\n') {
            text.pop();
        }
        if text.ends_with('\r') {
            text.pop();
        }
        text
    }

    pub(crate) fn line_to_char(&self, line: usize) -> usize {
        self.rope.line_to_char(line.min(self.len_lines()))
    }

    pub(crate) fn char_to_line(&self, char_idx: usize) -> usize {
        self.rope.char_to_line(char_idx.min(self.len_chars()))
    }

    pub(crate) fn line_col(&self, char_idx: usize) -> (usize, usize) {
        let idx = char_idx.min(self.len_chars());
        let line = self.char_to_line(idx);
        (line, idx - self.line_to_char(line))
    }

    pub(crate) fn line_col_to_char(&self, line: usize, col: usize) -> usize {
        if line >= self.len_lines() {
            return self.len_chars();
        }
        let start = self.line_to_char(line);
        let end = if line + 1 == self.len_lines() {
            self.len_chars()
        } else {
            let last = self.line_to_char(line + 1) - 1;
            last - usize::from(
                last > start && self.rope.char(last - 1) == '\r' && self.rope.char(last) == '\n',
            )
        };
        start + col.min(end - start)
    }

    pub(crate) fn replace_range(
        &mut self,
        range: Range<usize>,
        text: &str,
        before: SelectionSet,
        after: SelectionSet,
        label: &str,
    ) -> EditDelta {
        let start = range.start.min(self.len_chars());
        let end = range.end.clamp(start, self.len_chars());
        let deleted = self.rope.slice(start..end).to_string();
        let delta = self.splice(start, end - start, text, None);
        self.undo.push(UndoEntry {
            applied_version: self.version,
            char_start: start,
            deleted,
            inserted: text.to_owned(),
            before,
            after,
            label: label.to_owned(),
        });
        delta
    }

    // Replay uses the same coordinate system and invalidation as a fresh edit,
    // without pushing another entry or discarding the redo branch.
    fn splice(
        &mut self,
        start: usize,
        old_char_len: usize,
        text: &str,
        undo_of: Option<u64>,
    ) -> EditDelta {
        let end = start + old_char_len;
        let start_line = self.rope.char_to_line(start);
        let old_end_line = self.rope.char_to_line(end);
        let new_char_len = text.chars().count();
        if let Some(records) = &mut self.journal {
            // Bound retained paste data as well as record count. Gaps force a rebuild.
            if text.len() > 64 * 1024 {
                records.clear();
            } else {
                if records.len() == 64 {
                    records.remove(0);
                }
                let start_byte = self.rope.char_to_byte(start);
                records.push(SpliceRecord {
                    undo_of,
                    version: self.version + 1,
                    start_byte,
                    old_end_byte: self.rope.char_to_byte(end),
                    new_end_byte: start_byte + text.len(),
                    start_char: start,
                    old_end_char: end,
                    new_end_char: start + new_char_len,
                    inserted: text.into(),
                });
            }
        }
        self.rope.remove(start..end);
        self.rope.insert(start, text);
        self.version += 1;
        EditDelta {
            start_line,
            old_end_line,
            new_end_line: self.rope.char_to_line(start + new_char_len),
            char_start: start,
            old_char_len,
            new_char_len,
        }
    }

    pub(crate) fn undo_len(&self) -> usize {
        self.undo.undo_len()
    }
    pub(crate) fn redo_len(&self) -> usize {
        self.undo.redo_len()
    }
    pub(crate) fn is_at_saved(&self) -> bool {
        !self.dirty()
    }

    pub(crate) fn undo(&mut self) -> Option<(EditDelta, SelectionSet)> {
        let entry = self.undo.pop_undo()?;
        let delta = self.splice(
            entry.char_start,
            entry.inserted.chars().count(),
            &entry.deleted,
            Some(entry.applied_version),
        );
        Some((delta, entry.before))
    }

    pub(crate) fn redo(&mut self) -> Option<(EditDelta, SelectionSet)> {
        let entry = self.undo.pop_redo(self.version + 1)?;
        let delta = self.splice(
            entry.char_start,
            entry.deleted.chars().count(),
            &entry.inserted,
            None,
        );
        Some((delta, entry.after))
    }

    pub(crate) fn sha256_digest(&self) -> [u8; 32] {
        let mut digest = Sha256::new();
        for chunk in self.rope.chunks() {
            digest.update(chunk.as_bytes());
        }
        digest.finalize().into()
    }

    pub(crate) fn roundtrip_lossy(&self) -> bool {
        self.encoding.roundtrip_lossy
    }

    pub(crate) fn to_bytes(&self) -> Result<Vec<u8>, EncodeError> {
        if self.roundtrip_lossy() {
            return Err(EncodeError::LossyRoundtrip {
                encoding: self.encoding.encoding.name(),
            });
        }
        encode_text(&self.rope.to_string(), self.encoding, self.eol)
    }

    pub(crate) fn mark_saved(&mut self) {
        self.saved_eol = self.eol;
        self.undo.mark_saved();
    }

    pub(crate) fn notify_opened(&self, sink: &dyn HistorySink) {
        if let Ok(bytes) = self.to_bytes() {
            self.notify_opened_bytes(sink, bytes.into());
        } else {
            sink.record(HistoryEvent::Opened {
                path: self.path.clone(),
                sha256: self.sha256_digest(),
                bytes: None,
            });
        }
    }
    pub(crate) fn notify_opened_bytes(&self, sink: &dyn HistorySink, raw: Arc<[u8]>) {
        sink.record(HistoryEvent::Opened {
            path: self.path.clone(),
            sha256: Sha256::digest(&raw).into(),
            bytes: Some(raw),
        });
    }

    pub(crate) fn notify_saved(&self, sink: &dyn HistorySink) {
        if let Ok(bytes) = self.to_bytes() {
            self.notify_saved_bytes(sink, bytes.into());
        } else {
            sink.record(HistoryEvent::Saved {
                path: self.path.clone(),
                sha256: self.sha256_digest(),
                bytes: None,
            });
        }
    }
    pub(crate) fn notify_saved_bytes(&self, sink: &dyn HistorySink, raw: Arc<[u8]>) {
        sink.record(HistoryEvent::Saved {
            path: self.path.clone(),
            sha256: Sha256::digest(&raw).into(),
            bytes: Some(raw),
        });
    }
}

#[cfg(test)]
#[path = "document_tests.rs"]
mod document_tests;
