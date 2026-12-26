#![deny(unsafe_code)]
use super::{blame_popup::Detail, *};
use crate::commands::tree::tui::{
    theme::Tier,
    ui::{
        PreviewMode, Toast, ToastKind,
        diff::blame::{BlameGutterRow as Row, format_blame_cell},
        editor::{CompareBase, LineMap, LineMapKey},
        editor_chrome::{change_lane::LineChangeMark, contribution::StatusSegment},
    },
};
use file_manager::{DiffSideSpec, PairViewer};
use std::{path::Path, time::Duration};
use vibe_wt::git_client::{
    blame::{BlameReport, BlameTarget, age_bucket},
    blame_service::*,
};

pub(super) struct OriginalLane;
impl ChangeProvider for OriginalLane {
    fn line_change(&self, _: usize) -> Option<LineChangeMark> {
        None
    }
}
#[derive(Default)]
pub(super) struct Canvas {
    pub enabled: bool,
    pub rows: Vec<Option<Row>>,
    pub hits: Vec<(Rect, usize, Row)>,
    pub hidden: bool,
    notice: Option<String>,
    marks_only: bool,
    pub map: Option<LineMap>,
    pub shifts: Vec<(usize, usize, usize, bool)>,
    pub slot: Option<Rect>,
}
#[derive(Default)]
pub(in super::super) struct Controller {
    pub(super) viewer_map: Option<std::sync::mpsc::Receiver<Option<LineMap>>>,
    viewer_rows: Option<Vec<Option<Row>>>,
    pub(super) service: BlameService,
    pub(super) ticket: Option<BlameTicket>,
    pub(super) request: Option<BlameRequest>,
    pub(super) detail: Option<Detail>,
    pub(super) diff: Option<PairViewer>,
    pub(super) log: bool,
    source: Option<(u8, PathBuf, String)>,
    progress: bool,
    pub(super) reverse: Option<usize>,
    pub(super) anchor: (u16, u16),
}
impl Controller {
    pub(in super::super) fn pending(&self) -> bool {
        self.viewer_map.is_some()
            || self.ticket.is_some()
            || self.diff.as_ref().is_some_and(|p| p.busy())
    }
    pub(super) fn cancel(&mut self) {
        if let Some(ticket) = self.ticket.take() {
            self.service.cancel(ticket);
        }
        self.progress = false;
    }
    pub(super) fn start(&mut self, r: BlameRequest) {
        self.cancel();
        self.ticket = Some(self.service.request(r.clone()));
        self.request = Some(r);
    }
}
impl Drop for Controller {
    fn drop(&mut self) {
        self.cancel();
    }
}
fn rows(r: &BlameReport) -> Vec<Option<Row>> {
    let commits: std::collections::HashMap<_, _> = r.commits.iter().map(|c| (&c.oid, c)).collect();
    let times = r.commits.iter().map(|c| c.author_time);
    let min = times.clone().min().unwrap_or_default();
    let max = times.max().unwrap_or_default();
    r.lines
        .iter()
        .map(|line| {
            let c = commits.get(&line.oid)?;
            Some(Row {
                date: chrono::DateTime::from_timestamp(c.author_time, 0)
                    .map(|d| d.format("%d.%m.%y").to_string())
                    .unwrap_or_default(),
                author: c.author.clone(),
                summary: Some(c.summary.clone()),
                oid: Some(c.oid.clone()),
                age_bucket: age_bucket(c.author_time, min, max),
                latest: c.author_time == max,
                uncommitted: false,
            })
        })
        .collect()
}
// A positional counterpart in a replacement is not evidence of authorship.
fn committed_line(map: &LineMap, i: usize) -> Option<usize> {
    let next = map.hunks.partition_point(|h| h.new_lines.end <= i);
    if map
        .hunks
        .get(next)
        .is_some_and(|h| h.new_lines.contains(&i))
    {
        return None;
    }
    map.new_to_old(i)
}
fn local(label: &str) -> Row {
    Row {
        author: label.into(),
        uncommitted: true,
        ..Default::default()
    }
}
impl FileEditSession {
    pub(super) fn blame_key(&self, e: &Event) -> Option<A> {
        if let Some(action) = self.review_view.options.binding(e) {
            return Some(action);
        }
        matches!(e,Event::Key(k) if k.modifiers==ratatui_crossterm::crossterm::event::KeyModifiers::ALT && k.code==K::Char('b')).then_some(A::Command("blame.toggle"))
    }
    pub(super) fn blame_visible(&self) -> bool {
        self.blame.enabled
            && self.zen.is_none()
            && !matches!(&self.editor,Markdown(m) if matches!(m.mode(),PreviewMode::Reading|PreviewMode::Split))
    }
    fn blame_rev(&self) -> &str {
        if self.original() {
            match &self.live.base {
                CompareBase::Branch { oid, .. } | CompareBase::Revision { oid, .. } => return oid,
                _ => {}
            }
        }
        "HEAD"
    }
    pub(super) fn blame_line(&self, n: usize, l: UiLang) -> Option<Row> {
        if self.original() {
            let row = self.blame.rows.get(n)?;
            if self.blame_rev() != "HEAD"
                && self
                    .live
                    .latest
                    .as_ref()
                    .is_some_and(|m| m.old_to_new(n).is_none())
            {
                return Some(local(&format!(
                    "{} {}",
                    l.tr("deleted after", "удалено после"),
                    match &self.live.base {
                        CompareBase::Branch { name, .. } => name,
                        CompareBase::Revision { spec, .. } => spec,
                        _ => &self.review_view.base_label,
                    }
                )));
            }
            return row.clone();
        }
        let map = self.blame.map.as_ref().or(self.live.latest.as_ref())?;
        let mut mapped = Some(n);
        for &(start, old, new, before) in self.blame.shifts.iter().rev() {
            mapped = mapped.and_then(|i| {
                if i < start {
                    Some(i)
                } else if i > new || i == new && before {
                    Some(i - new + old)
                } else {
                    None
                }
            });
        }
        if let Some(old) = mapped.and_then(|i| committed_line(map, i)) {
            return self.blame.rows.get(old)?.clone();
        }
        let saved = self.live.disk_matches(n);
        Some(local(if !saved && self.editor.is_dirty() {
            l.tr("unsaved", "не сохранено")
        } else if self.before_external_raw.is_some() {
            l.tr("external", "снаружи")
        } else {
            l.tr("you, uncommitted", "вы, не в коммите")
        }))
    }
    pub(super) fn paint_blame(&mut self, b: &mut Buffer, t: &Theme, l: UiLang, caret: usize) {
        self.blame.hits.clear();
        let chrome = match &mut self.editor {
            Source(e) => &mut e.review_chrome,
            Markdown(e) => e.review_chrome(),
        };
        let slot = chrome.slot;
        self.blame.slot = slot;
        let hidden = chrome.blame > 0 && slot.is_none();
        let marks = chrome.blame > 0 && slot.is_some_and(|r| r.width == 1);
        if marks != self.blame.marks_only || hidden != self.blame.hidden {
            self.blame.notice = if marks {
                Some(
                    l.tr(
                        "Blame: narrow window, marks only",
                        "Авторство: узкое окно, видны только метки",
                    )
                    .into(),
                )
            } else if hidden {
                Some(
                    l.tr(
                        "Blame hidden: narrow window",
                        "Авторство скрыто: узкое окно",
                    )
                    .into(),
                )
            } else {
                None
            };
        }
        self.blame.marks_only = marks;
        self.blame.hidden = hidden;
        if chrome.blame == 0 {
            return;
        }
        let visual = std::mem::take(&mut chrome.rows);
        if let Some(slot) = slot {
            for (y, n) in visual {
                if let Some(row) = self.blame_line(n, l) {
                    let rect = Rect::new(slot.x, y, slot.width, 1);
                    b.set_stringn(
                        slot.x,
                        y,
                        format_blame_cell(&row, slot.width, t.tier() == Tier::T0),
                        slot.width.into(),
                        row.style(t),
                    );
                    self.blame.hits.push((rect, n, row));
                }
            }
        }
        if slot.is_none_or(|s| s.width <= 10)
            && let Some(row) = self.blame_line(caret, l)
        {
            let short = row.oid.as_deref().map(|s| &s[..7]).unwrap_or_default();
            let chrome = match &mut self.editor {
                Source(e) => &mut e.review_chrome,
                Markdown(e) => e.review_chrome(),
            };
            chrome.caret = Some(StatusSegment {
                id: "blame.caret",
                label: format!("{short} {}", row.author).trim().into(),
                compact: Some(if short.is_empty() {
                    row.author
                } else {
                    short.into()
                }),
                drop_rank: 3,
                action: Some("action://vibe.editor.shell/blame.toggle"),
            });
        }
    }
}
fn file_request(path: &Path, rev: &str) -> Option<BlameRequest> {
    let file = path.canonicalize().ok()?;
    let root = vibe_wt::RepoContext::discover(file.parent()?)
        .ok()?
        .worktree_root?;
    let mut r = BlameRequest::new(&root, file.strip_prefix(&root).ok()?);
    r.target = BlameTarget::Revision(rev.into());
    Some(r)
}
impl WorkspaceApp {
    pub(super) fn blame_pair(&mut self) -> Option<&mut PairViewer> {
        if self.blame.diff.is_some() {
            return self.blame.diff.as_mut();
        }
        if self.file_edit.is_some() {
            return self.file_edit.as_mut()?.compare.as_mut();
        }
        self.active_pair()
    }
    pub(super) fn blame_toast(&mut self, msg: String) {
        self.flash = Some(Toast::new(msg, ToastKind::Info, Duration::from_secs(3)));
    }
    fn blame_source(&mut self) -> Option<(u8, PathBuf, String)> {
        if let Some(p) = self.blame_pair() {
            let v = p.view.get_mut();
            if !v.blame_enabled {
                return None;
            }
            if let DiffSideSpec::Revision {
                worktree_root,
                rel_path,
                rev,
                ..
            } = &p.pair[usize::from(!v.blame_side_is_old)]
            {
                return Some((2, worktree_root.join(rel_path), rev.clone()));
            }
            return None;
        }
        if let Some(s) = &self.file_edit {
            return s
                .blame
                .enabled
                .then(|| (0, s.path.clone(), s.blame_rev().into()));
        }
        if self.active == Screen::Files
            && let Some(v) = self.files.viewer_mut()
            && v.blame_enabled
        {
            return Some((1, v.blame_path()?.into(), "HEAD".into()));
        }
        None
    }
    fn new_request(&mut self, id: u8, path: &Path, rev: &str) -> Option<BlameRequest> {
        if id == 2
            && let Some(p) = self.blame_pair()
        {
            let v = p.view.get_mut();
            if let DiffSideSpec::Revision {
                worktree_root,
                rel_path,
                ..
            } = &p.pair[usize::from(!v.blame_side_is_old)]
            {
                let mut req = BlameRequest::new(worktree_root, rel_path);
                req.target = BlameTarget::Revision(rev.into());
                return Some(req);
            }
        }
        let mut req = file_request(path, rev)?;
        if id == 1 {
            let (tx, rx) = std::sync::mpsc::channel();
            self.blame.viewer_map = Some(rx);
            let root = req.root.clone();
            let path = req.path.clone();
            std::thread::spawn(move || {
                let map = (|| {
                    let old = vibe_wt::git_client::read_revision_blob_bounded(
                        &root,
                        "HEAD",
                        path.to_str()?,
                        crate::commands::tree::tui::ui::diff::HARD_DIFF_MAX_BYTES,
                    )
                    .ok()??;
                    if old.truncated || old.is_binary || old.is_protected_secret {
                        return None;
                    }
                    let file = root.join(path);
                    if file.metadata().ok()?.len()
                        > crate::commands::tree::tui::ui::diff::HARD_DIFF_MAX_BYTES as u64
                    {
                        return None;
                    }
                    let new = fs::read_to_string(file).ok()?;
                    let base = CompareBase::default();
                    Some(LineMap::compute(
                        base.clone(),
                        LineMapKey::new(0, 0, &base, 0),
                        std::str::from_utf8(&old.bytes).ok()?,
                        &new,
                        false,
                    ))
                })();
                let _ = tx.send(map);
            });
        }
        if id == 0
            && let Some(s) = &mut self.file_edit
        {
            s.blame.rows.clear();
            s.blame.map = None;
            if let Some(fc) = s.live.disk.as_ref().and_then(|d| d.file_changes())
                && let Some(old) = &fc.old_path
            {
                req.path = old.into();
            }
            if !s.original()
                && !matches!(s.live.base, CompareBase::Head { .. })
                && let Some((base, text, _)) = s.head()
            {
                s.blame.map = Some(LineMap::compute(
                    base.clone(),
                    LineMapKey::new(0, 0, &base, 0),
                    &text,
                    &s.live.snapshot.to_string(),
                    false,
                ));
            }
        }
        Some(req)
    }
    pub(in super::super) fn sync_blame(&mut self) -> bool {
        let l = self.lang;
        let mut changed = self.blame.diff.as_mut().is_some_and(|p| p.poll());
        let mut detail = None;
        let mut number = None;
        let mut notice = None;
        if let Some(p) = self.blame_pair() {
            detail = p.detail.take();
            notice = p.view.get_mut().blame_notice.take();
        } else if let Some(s) = &mut self.file_edit {
            notice = s.blame.notice.take();
        } else if let Some(v) = self.files.viewer_mut() {
            if let Some(n) = v.blame_detail_pending.take() {
                number = Some(n);
                self.blame.anchor = v.blame_anchor(n);
                detail = v.blame_rows.get(n.saturating_sub(1)).cloned().flatten();
            }
            v.blame_request_pending = false;
        }
        if let Some(msg) = notice {
            self.blame_toast(msg);
            changed = true;
        }
        if let Some(row) = detail {
            self.blame.detail = Some(Detail::new(row, None, number));
            changed = true;
        }
        let source = self.blame_source();
        if self.blame.source != source {
            self.blame.cancel();
            self.blame.request = None;
            self.blame.viewer_rows = None;
            self.blame.viewer_map = None;
            self.blame.reverse = None;
            self.blame.source = source.clone();
            changed = true;
            if let Some((id, path, rev)) = &source {
                if let Some(r) = self.new_request(*id, path, rev) {
                    self.blame.start(r);
                } else {
                    self.blame_toast(l.tr("No repository", "Нет репозитория").into());
                }
            }
        }
        if let Some(rx) = &self.blame.viewer_map
            && self.blame.viewer_rows.is_some()
        {
            match rx.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => return changed,
                result => {
                    let data = self.blame.viewer_rows.take().unwrap();
                    self.blame.viewer_map = None;
                    if let Some(v) = self.files.viewer_mut() {
                        v.blame_rows = if let Ok(Some(map)) = result {
                            (0..v.text.lines().count().max(data.len()))
                                .map(|i| {
                                    committed_line(&map, i)
                                        .and_then(|n| data.get(n).cloned().flatten())
                                        .or_else(|| {
                                            Some(local(
                                                l.tr("you, uncommitted", "вы, не в коммите"),
                                            ))
                                        })
                                })
                                .collect()
                        } else {
                            data
                        };
                    }
                    return true;
                }
            }
        }
        let Some(ticket) = self.blame.ticket else {
            return changed;
        };
        let result = self.blame.service.poll(ticket);
        if let BlameProgress::Pending { elapsed_ms, .. } = result {
            if elapsed_ms > 150 && !self.blame.progress {
                self.blame.progress = true;
                self.blame_toast(
                    l.tr(
                        "Loading blame… Esc: Cancel",
                        "Загрузка авторства… Esc: отмена",
                    )
                    .into(),
                );
                return true;
            }
            return changed;
        }
        if self.blame.progress {
            self.flash = None;
        }
        self.blame.cancel();
        match result {
            BlameProgress::Ready(r) => {
                if let Some(n) = self.blame.reverse.take() {
                    if let Some(d) = &mut self.blame.detail {
                        d.row.summary = Some(
                            r.lines
                                .iter()
                                .find(|line| line.line == n + 1)
                                .and_then(|line| line.deleted_by_oid.clone())
                                .unwrap_or_else(|| {
                                    l.tr("Deletion unknown", "Удаление не установлено").into()
                                }),
                        );
                    }
                    return true;
                }
                let data = rows(&r);
                if let Some(p) = self.blame_pair() {
                    p.view.get_mut().blame_rows = data;
                } else if let Some(s) = &mut self.file_edit {
                    s.blame.rows = data;
                } else if let Some(v) = self.files.viewer_mut() {
                    if self.blame.viewer_map.is_some() {
                        self.blame.viewer_rows = Some(data);
                    } else {
                        v.blame_rows = data;
                    }
                }
            }
            BlameProgress::Failed(err) => {
                self.blame.viewer_map = None;
                self.blame.reverse = None;
                self.blame_toast(err);
            }
            _ => {}
        }
        true
    }
}
