#![deny(unsafe_code)]
use super::{git_changes::LiveGitChanges, *};
use crate::commands::tree::tui::ui::editor::{
    CompareBase, LineMap, LineMapKey, LineMapRequest, LineMapService, TextDocument,
    anchors::{self, Bias, Shifted, Unit},
};
use ropey::Rope;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct LiveLineMap {
    service: LineMapService,
    pub(super) base: CompareBase,
    pub(super) base_text: Arc<str>,
    pub(super) base_tail: &'static str,
    previous: Option<LineMap>,
    doc_epoch: u64,
    last_ver: u64,
    pub(super) latest: Option<LineMap>,
    pub(super) disk: Option<Arc<LiveGitChanges>>,
    pub(super) disk_rope: Rope,
    pub(super) snapshot: Rope,
    // Byte offsets in the current document paired with original disk rows.
    rows: Vec<(usize, usize)>,
}
impl SessionEditor {
    pub(super) fn document(&self) -> &TextDocument {
        match self {
            Source(s) => s.document(),
            Markdown(m) => m.document(),
        }
    }
}
impl LiveLineMap {
    pub(super) fn switch(&mut self, base: CompareBase, text: Arc<str>, tail: &'static str) {
        self.base = base;
        self.base_text = text;
        self.base_tail = tail;
        self.doc_epoch += 1;
        // Only retain one exact, small, unedited comparison. The caller
        // computes a miss synchronously; do not dispatch a duplicate diff.
        let previous = self.previous.take();
        self.previous = self.latest.take().filter(|m| {
            m.key.doc_version == self.last_ver
                && !m.has_stale()
                && self.snapshot.len_bytes() <= 4 * 1024 * 1024
                && matches!(
                    m.base,
                    CompareBase::Head { oid: Some(_) } | CompareBase::Index { digest: Some(_) }
                )
        });
        let key = self.request(Arc::default()).key;
        if let Some(mut map) = previous
            && map.base == self.base
            && map.key.doc_version == self.last_ver
            && map.key.cl_revision == key.cl_revision
        {
            map.key = key;
            self.latest = Some(map);
        }
    }
    fn request(&self, new_text: Arc<str>) -> LineMapRequest {
        let revision = self
            .disk
            .as_ref()
            .and_then(|d| d.file_changes())
            .map_or(0, |fc| fc.revision.store_revision);
        LineMapRequest {
            base: self.base.clone(),
            key: LineMapKey::new(self.doc_epoch, self.last_ver, &self.base, revision),
            old_text: self.base_text.clone(),
            new_text,
            show_anyway: false,
        }
    }
    pub(super) fn disk_matches(&self, n: usize) -> bool {
        self.snapshot.get_line(n).is_some_and(|line| {
            self.disk_rope.get_line(n) == Some(line)
                || self.rows.iter().any(|&(at, i)| {
                    self.snapshot.byte_to_line(at) == n && self.disk_rope.line(i) == line
                })
        })
    }
    fn matching(&self) -> BTreeMap<usize, usize> {
        self.rows
            .iter()
            .filter_map(|&(at, original)| {
                let line = self.snapshot.byte_to_line(at);
                (self.snapshot.line(line) == self.disk_rope.line(original))
                    .then_some((line, original))
            })
            .collect()
    }
}
impl FileEditSession {
    fn base_text(&self, bytes: &[u8]) -> Option<Arc<str>> {
        if matches!(self.editor, Markdown(_)) {
            Some(file_edit_prompt::read_markdown(bytes).ok()?.0.into())
        } else {
            Some(encoding::decode_bytes(bytes).0.into())
        }
    }
    pub(super) fn head(&self) -> Option<(CompareBase, Arc<str>, &'static str)> {
        let fc = self.live_git.as_ref()?.file_changes()?;
        let oid = fc.revision.head_oid.clone();
        let empty_head = || {
            matches!(
                fc.availability,
                vibe_wt::git_client::file_changes::ChangeAvailability::Tracked
            )
            .then(|| (CompareBase::Head { oid: oid.clone() }, Arc::from(""), ""))
        };
        let Some(rev) = oid.as_deref() else {
            return empty_head();
        };
        let file = self.path.canonicalize().ok()?;
        let root = vibe_wt::RepoContext::discover(file.parent()?)
            .ok()?
            .worktree_root?;
        let path = fc.old_path.as_deref().unwrap_or(&fc.path);
        let Some(blob) = vibe_wt::git_client::read_revision_blob_bounded(
            &root,
            rev,
            path,
            crate::commands::tree::tui::ui::diff::HARD_DIFF_MAX_BYTES,
        )
        .ok()?
        else {
            return empty_head();
        };
        if blob.truncated || blob.is_binary || blob.is_protected_secret {
            return None;
        }
        Some((
            CompareBase::Head { oid },
            if matches!(self.editor, Source(_)) {
                self.review_view.options.revision_text(&blob.bytes)?
            } else {
                self.base_text(&blob.bytes)?
            },
            file_edit_prompt::read_markdown(&blob.bytes[..])
                .map(|v| v.3)
                .unwrap_or_default(),
        ))
    }
    pub(super) fn reset_map(&mut self) {
        self.blame.shifts.clear();
        let doc = self.editor.document();
        self.anchors.sync(doc);
        let rope = doc.rope();
        let text: Arc<str> = rope.to_string().into();
        let (base, base_text, tail) = self
            .head()
            .or_else(|| {
                let raw = self.before_external_raw.as_deref()?;
                Some((
                    CompareBase::BeforeExternal {
                        id: None,
                        sha256: reload::sha(raw),
                    },
                    self.base_text(raw)?,
                    file_edit_prompt::read_markdown(raw)
                        .map(|v| v.3)
                        .unwrap_or_default(),
                ))
            })
            .unwrap_or_else(|| {
                (
                    CompareBase::Disk {
                        sha256: self.saved_sha256.unwrap_or_default(),
                    },
                    self.saved_raw
                        .as_deref()
                        .and_then(|b| self.base_text(b))
                        .unwrap_or_default(),
                    self.saved_raw
                        .as_deref()
                        .and_then(|b| file_edit_prompt::read_markdown(b).ok())
                        .map(|v| v.3)
                        .unwrap_or_default(),
                )
            });
        let disk_text = self
            .saved_raw
            .as_deref()
            .and_then(|b| self.base_text(b))
            .unwrap_or_default();
        let live = &mut self.live;
        live.previous = None;
        live.doc_epoch += 1;
        live.last_ver = doc.version();
        live.disk = self.live_git.clone();
        live.disk_rope = Rope::from_str(&disk_text);
        live.snapshot = rope.clone();
        live.rows = live
            .disk
            .iter()
            .flat_map(|d| d.marked_lines())
            .filter(|&i| i < rope.len_lines() && i < live.disk_rope.len_lines())
            .map(|i| (rope.line_to_byte(i), i))
            .collect();
        live.base_tail = tail;
        live.base = base;
        live.base_text = base_text;
        live.latest = None;
        live.service.request_immediate(live.request(text));
        self.sync_review_base();
    }
    pub(super) fn publish_map(&mut self) {
        self.review_view.projection_rev += 1;
        let live = &self.live;
        let Some(map) = &live.latest else { return };
        let wide = self.shell.prefs.shell.ambiguous_width
            == crate::commands::tree::tui::settings::page_prefs::AmbiguousWidth::Wide;
        let mut changes =
            LiveGitChanges::project(live.disk.as_deref(), map, &live.matching(), wide);
        self.project_review(&mut changes);
        self.live_git = (live.disk.is_some() || changes.has_marks() || self.review_view.explicit)
            .then(|| Arc::new(changes));
        self.publish_changes();
    }
    pub(super) fn poll_map(&mut self) -> bool {
        let doc = self.editor.document();
        let live = &mut self.live;
        let changed = doc.version() != live.last_ver;
        if changed {
            self.anchors.sync(doc);
            if let Some(edits) = doc.edits_since(live.last_ver) {
                for edit in edits {
                    let r = edit.rec;
                    if self.blame.enabled {
                        let start = live.snapshot.char_to_line(r.start_char);
                        let old = live.snapshot.char_to_line(r.old_end_char);
                        let new = start + r.inserted.matches('\n').count();
                        let before = live.snapshot.line_to_char(old) == r.old_end_char
                            && (r.inserted.ends_with('\n') || r.inserted.is_empty());
                        self.blame.shifts.push((start, old, new, before));
                    }
                    live.snapshot.remove(r.start_char..r.old_end_char);
                    live.snapshot.insert(r.start_char, &r.inserted);
                    if let Some(map) = &mut live.latest {
                        map.apply_edit(&edit, &live.snapshot);
                        if let Some(head) = &mut self.blame.map {
                            head.apply_edit(&edit, &live.snapshot);
                        }
                    }
                    for (at, _) in &mut live.rows {
                        *at = match anchors::shift(
                            *at..*at,
                            Unit::Bytes,
                            (Bias::Right, Bias::Right),
                            &edit,
                        ) {
                            Shifted::Live(range) => range.start,
                            Shifted::Deleted { at, .. } => at,
                        };
                    }
                }
            } else {
                live.latest = None;
                live.rows.clear();
                live.snapshot = doc.rope().clone();
            }
            live.last_ver = doc.version();
            live.service.schedule_rope(
                live.request(Arc::default()),
                doc.rope().clone(),
                Instant::now(),
            );
        }
        live.service.flush_due(Instant::now());
        if let Some(map) = live
            .service
            .poll()
            .filter(|m| m.key.doc_epoch == live.doc_epoch)
        {
            if self.blame.map.is_none() {
                self.blame.shifts.clear();
            }
            live.latest = Some(map);
            self.publish_map();
            true
        } else {
            if changed {
                self.publish_map()
            }
            changed
        }
    }
    pub(super) fn refresh_line_map_now(&mut self) {
        self.poll_map();
        let live = &mut self.live;
        let req = live.request(live.snapshot.to_string().into());
        live.latest = Some(LineMap::compute(
            req.base,
            req.key,
            &req.old_text,
            &req.new_text,
            false,
        ));
        self.publish_map();
    }
}
