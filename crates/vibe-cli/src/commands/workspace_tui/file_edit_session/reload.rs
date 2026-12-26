#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::ui::{
    editor::{
        HistoryEvent, OpenClass, TextDocument,
        anchors::{Bias, Unit},
        anchors_l2_l3::{self as l2, ResolvedAnchor::*},
    },
    system::modal::*,
};
use ratatui_crossterm::crossterm::event::{MouseButton, MouseEventKind};
use sha2::{Digest, Sha256};
use std::{io::Read, path::Path, time::Duration};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReloadTrigger {
    FocusReturn,
    PreSave,
    Poll,
    ExplicitNotify,
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ExternalCheckOutcome {
    Unchanged,
    ReloadedClean,
    Conflict,
    Unavailable(String),
}
#[derive(PartialEq, Eq)]
pub(super) enum ConflictDecision {
    Pending,
    KeepBuffer,
}
pub(super) struct ExternalConflictState {
    disk_sha256: [u8; 32],
    stamp: (u64, SystemTime),
    decision: ConflictDecision,
    disk: Arc<[u8]>,
    focus: usize,
    buttons: [Rect; 3],
}
/// Immutable sides for the read-only disk → buffer comparison.
pub(crate) struct ExternalCompare {
    pub path: PathBuf,
    pub disk: Arc<[u8]>,
    pub buffer: Arc<[u8]>,
}
pub(super) fn sha(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}
pub(super) fn read_disk(
    path: &Path,
    stamp: (u64, SystemTime),
    markdown: bool,
) -> Result<Arc<[u8]>> {
    let limit = if markdown { 2 } else { 100 } * 1024 * 1024;
    ensure!(stamp.0 <= limit, "File exceeds editor size limit");
    let mut file = options().read(true).open(path)?;
    ensure!(
        regular(&file.metadata()?)? == stamp,
        "File changed while opening"
    );
    let mut bytes = Vec::new();
    Read::by_ref(&mut file)
        .take(stamp.0 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 == stamp.0
            && regular(&file.metadata()?)? == stamp
            && regular(&fs::symlink_metadata(path)?)? == stamp,
        "File changed while reading"
    );
    Ok(bytes.into())
}
pub(super) fn decode(
    path: &Path,
    raw: &[u8],
    markdown: bool,
    lang: UiLang,
    prefs: EditorPrefs,
) -> Result<(SessionEditor, EncodingInfo, Eol, &'static str)> {
    let title = path.display().to_string();
    if markdown {
        let (text, info, eol, trailing) = file_edit_prompt::read_markdown(raw)?;
        let config = MarkdownEditorConfig::document(title, lang).with_base_dir(parent(path)?);
        let mut editor = MarkdownEditor::with_config(&text, config);
        editor.trailing = trailing;
        editor.file_session = true;
        editor.set_reading_locked(info.roundtrip_lossy);
        editor.column_width = prefs.column_width;
        Ok((Markdown(Box::new(editor)), info, eol, trailing))
    } else {
        let plain = match encoding::classify_open(raw.len(), &raw[..raw.len().min(8192)]) {
            OpenClass::Binary => anyhow::bail!("Binary file — open with F3 Viewer"),
            OpenClass::TooLarge { bytes } => {
                anyhow::bail!("File exceeds 100 MiB ({bytes} B) — open with F3 Viewer")
            }
            OpenClass::PlainOnly => true,
            OpenClass::Full => false,
        };
        let doc = TextDocument::from_bytes(raw, Some(path.to_owned()));
        let info = doc.encoding();
        let editor = SourceEditor::from_document(doc, title, lang, prefs, plain);
        Ok((Source(Box::new(editor)), info, Eol::Lf, ""))
    }
}
impl WorkspaceApp {
    pub(crate) fn on_focus_gained(&mut self) {
        if let Some(s) = &mut self.file_edit {
            s.check_external_change(
                ReloadTrigger::FocusReturn,
                self.history_sink.as_ref(),
                self.lang,
            );
        }
    }
    pub(crate) fn notify_editor_changed(&mut self) {
        if let Some(s) = &mut self.file_edit {
            s.check_external_change(
                ReloadTrigger::ExplicitNotify,
                self.history_sink.as_ref(),
                self.lang,
            );
        }
    }
    pub(crate) fn take_external_compare(&mut self) -> Option<ExternalCompare> {
        self.file_edit.as_mut()?.compare_request.take()
    }
}
impl FileEditSession {
    pub(super) fn buffer_bytes(&self, lang: UiLang) -> Result<Arc<[u8]>> {
        let bytes = match &self.editor {
            Source(e) => e.to_bytes(),
            Markdown(_) if self.md_encoding.roundtrip_lossy => Err(EncodeError::LossyRoundtrip {
                encoding: self.md_encoding.encoding.name(),
            }),
            Markdown(e) => {
                let mut text = e.value();
                text.push_str(e.trailing);
                encoding::encode_text(&text, self.md_encoding, self.md_eol)
            }
        }
        .map_err(|err| anyhow::anyhow!(encode_notice(err, lang)))?;
        Ok(bytes.into())
    }
    pub(crate) fn check_external_change(
        &mut self,
        trigger: ReloadTrigger,
        sink: &dyn HistorySink,
        lang: UiLang,
    ) -> ExternalCheckOutcome {
        use ExternalCheckOutcome::*;
        if trigger == ReloadTrigger::Poll
            && self.last_external_poll.elapsed() < Duration::from_secs(2)
        {
            return Unchanged;
        }
        self.last_external_poll = Instant::now();
        match self.check_disk(trigger, sink, lang) {
            Ok(outcome) => {
                self.external_error = None;
                outcome
            }
            Err(err) => {
                let reason = format!(
                    "{}: {err}",
                    lang.tr("Cannot reload file", "Не удалось перечитать файл")
                );
                if self.external_error.as_ref() != Some(&reason) {
                    self.shell.set_notice(reason.clone());
                    self.external_error = Some(reason.clone());
                }
                Unavailable(reason)
            }
        }
    }
    fn check_disk(
        &mut self,
        trigger: ReloadTrigger,
        sink: &dyn HistorySink,
        lang: UiLang,
    ) -> Result<ExternalCheckOutcome> {
        use ExternalCheckOutcome::*;
        let m = match fs::symlink_metadata(&self.path) {
            Err(e) if self.snapshot.is_none() && e.kind() == std::io::ErrorKind::NotFound => {
                self.external_conflict = None;
                return Ok(Unchanged);
            }
            other => other?,
        };
        let stamp = regular(&m)?;
        if trigger == ReloadTrigger::Poll
            && Some(stamp) == self.snapshot
            && self.external_conflict.is_none()
        {
            return Ok(Unchanged);
        }
        let disk = read_disk(&self.path, stamp, matches!(self.editor, Markdown(_)))?;
        let hash = sha(&disk);
        if Some(hash) == self.saved_sha256 {
            self.snapshot = Some(stamp);
            self.external_conflict = None;
            return Ok(Unchanged);
        }
        if self.editor.is_dirty() {
            if let Some(c) = &mut self.external_conflict
                && c.disk_sha256 == hash
            {
                c.stamp = stamp;
                // Keeping is not permission to overwrite. Save explicitly reopens the choices.
                if trigger == ReloadTrigger::PreSave {
                    c.decision = ConflictDecision::Pending;
                }
                return Ok(Conflict);
            }
            self.record_external(sink, disk.clone());
            self.external_conflict = Some(ExternalConflictState {
                disk_sha256: hash,
                stamp,
                decision: ConflictDecision::Pending,
                disk,
                focus: 1,
                buttons: Default::default(),
            });
            return Ok(Conflict);
        }
        self.replace_disk(disk, stamp, sink, lang)?;
        Ok(ReloadedClean)
    }
    fn record_external(&self, sink: &dyn HistorySink, bytes: Arc<[u8]>) {
        sink.record(HistoryEvent::ExternalChange {
            path: Some(self.path.clone()),
            sha256: sha(&bytes),
            bytes: Some(bytes),
        });
    }
    fn replace_disk(
        &mut self,
        disk: Arc<[u8]>,
        stamp: (u64, SystemTime),
        sink: &dyn HistorySink,
        lang: UiLang,
    ) -> Result<()> {
        let (mut editor, info, eol, trailing) = decode(
            &self.path,
            &disk,
            matches!(self.editor, Markdown(_)),
            lang,
            self.reload_prefs,
        )?;
        ensure!(
            !info.roundtrip_lossy,
            "{}",
            lang.tr("Lossy decoding", "Декодирование с потерями")
        );
        let mut pos = self.location().position;
        let old = self.editor.stats_rope();
        let new = editor.stats_rope();
        let at = old.line_to_char(pos.line.min(old.len_lines() - 1));
        let fp = l2::compute_fingerprint(
            at..at,
            Unit::Chars,
            (Bias::Right, Bias::Right),
            old,
            &Default::default(),
        );
        let line = match l2::remap_l2(&fp, old, new) {
            Exact(r) | Shifted(r) | Uncertain(r) => new.char_to_line(r.start),
            Lost { line_hint } => line_hint.min(new.len_lines() - 1),
        };
        pos.scroll_top = line.saturating_sub(pos.line.saturating_sub(pos.scroll_top));
        pos.line = line;
        let page = self.shell.prefs;
        match &mut editor {
            Markdown(e) => e.set_page(&page, Some(&self.path), None),
            Source(e) => e.set_page(&page, Some(&self.path), None),
        }
        self.review_view.options.configure(&mut editor);
        editor.restore_position(pos);
        if self.editor.is_dirty() {
            // Capture the unsaved revision, never report it as a successful save.
            history::opened(sink, &self.path, self.buffer_bytes(lang)?);
        }
        self.record_external(sink, disk.clone());
        self.before_external_raw = self.saved_raw.replace(disk.clone());
        self.saved_sha256 = Some(sha(&disk));
        self.snapshot = Some(stamp);
        self.md_encoding = info;
        self.md_eol = eol;
        debug_assert!(
            matches!(&self.editor, Source(_))
                || matches!(&self.editor,Markdown(e) if e.trailing==trailing)
        );
        self.anchors.reset_document(editor.document().version());
        self.editor = editor;
        self.cached_stats = None;
        self.external_conflict = None;
        self.prompt = None;
        self.refresh_git_changes();
        self.shell
            .set_notice(lang.tr("Reloaded external change", "Файл обновлён снаружи"));
        Ok(())
    }
    pub(super) fn external_pending(&self) -> bool {
        self.external_conflict
            .as_ref()
            .is_some_and(|c| c.decision == ConflictDecision::Pending)
    }
    pub(super) fn handle_external(
        &mut self,
        event: &Event,
        sink: &dyn HistorySink,
        lang: UiLang,
    ) -> bool {
        if !self.external_pending() {
            return false;
        }
        let c = self.external_conflict.as_mut().unwrap();
        let choice = match event {
            Event::Key(k) => match k.code {
                K::Left | K::BackTab => {
                    c.focus = (c.focus + 2) % 3;
                    return true;
                }
                K::Right | K::Tab => {
                    c.focus = (c.focus + 1) % 3;
                    return true;
                }
                K::Enter => c.focus,
                K::Esc => 1,
                _ => return true,
            },
            Event::Mouse(m) if m.kind == MouseEventKind::Down(MouseButton::Left) => {
                let Some(i) = c
                    .buttons
                    .iter()
                    .position(|b| b.contains((m.column, m.row).into()))
                else {
                    return true;
                };
                i
            }
            _ => return true,
        };
        let hash = c.disk_sha256;
        if choice == 1 {
            c.decision = ConflictDecision::KeepBuffer;
            return true;
        }
        if self.check_external_change(ReloadTrigger::ExplicitNotify, sink, lang)
            != ExternalCheckOutcome::Conflict
        {
            return true;
        }
        let Some(c) = &self.external_conflict else {
            return true;
        };
        if c.disk_sha256 != hash {
            return true;
        }
        let disk = c.disk.clone();
        let result = if choice == 0 {
            self.replace_disk(disk, c.stamp, sink, lang)
        } else {
            self.buffer_bytes(lang).map(|buffer| {
                self.compare_request = Some(ExternalCompare {
                    path: self.path.clone(),
                    disk,
                    buffer,
                });
            })
        };
        if let Err(e) = result {
            self.shell.set_notice(e.to_string());
        }
        true
    }
    pub(super) fn draw_external(&mut self, area: Rect, buf: &mut Buffer, t: &Theme, lang: UiLang) {
        let Some(c) = &mut self.external_conflict else {
            return;
        };
        let labels = [
            lang.tr("Reload", "Перечитать"),
            lang.tr("Keep buffer", "Оставить буфер"),
            lang.tr("Compare", "Сравнить"),
        ];
        let spec = ModalSpec {
            kind: ModalKind::Danger,
            title: lang.tr("File changed externally", "Файл изменён снаружи"),
            blocks: vec![ModalBlock::Warning(lang.tr(
                "Reload replaces unsaved changes.",
                "Перечитывание заменит несохранённые изменения.",
            ))],
            buttons: labels
                .into_iter()
                .enumerate()
                .map(|(i, label)| ModalButton {
                    label,
                    destructive: i == 0,
                    enabled: true,
                })
                .collect(),
            focused_button: c.focus,
            max_width: 72,
            max_height: 12,
            hint_entries: vec![],
        };
        c.buttons = Modal::paint(area, &spec, t, buf)
            .buttons
            .try_into()
            .unwrap_or_default();
    }
}
