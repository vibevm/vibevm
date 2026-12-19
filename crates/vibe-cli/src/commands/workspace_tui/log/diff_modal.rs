#![deny(unsafe_code)]
use super::super::file_manager::DiffSideSpec;
use super::*;
use crate::commands::tree::tui::{theme::Tier, ui::diff::*};
use anyhow::{Context, Result, ensure};
use std::{cell::RefCell, sync::mpsc};
use system::{
    hint_bar::{HintBar, HintEntry},
    modal::{ModalBlock, ModalKind},
    panel::Panel,
    wrap,
};
use vibe_wt::{WtEnv, git_client as git};
#[path = "diff_load.rs"]
mod load;
#[path = "diff_revert.rs"]
mod revert;
#[cfg(test)]
#[path = "diff_tests.rs"]
mod tests;
use load::{Loaded, Manifest};

type Bytes = (Vec<u8>, Vec<u8>);
pub(super) enum ComparisonKind {
    LoadCommitDiff(String),
    DiffTwoCommits(String, String),
    DiffCommitVsWt(String),
}

// Each modal owns its result channel: a closed viewer cannot accept late replies.
enum Reply {
    Manifest(Manifest),
    File(Loaded),
}
pub(super) struct LogDiff {
    manifest: Option<Arc<Manifest>>,
    index: usize,
    view: RefCell<DiffViewState>,
    rx: Option<mpsc::Receiver<Result<Reply>>>,
    writable: bool,
    show: bool,
    bytes: Bytes,
    notice: Option<String>,
    prompt: Option<revert::Prompt>,
    env: WtEnv,
    lang: UiLang,
}
fn sanitize(s: &str) -> String {
    s.replace(char::is_control, " ")
}
impl LogScreenState {
    pub(super) fn commit_diff(&mut self) {
        if let Some(id) = self.oid() {
            self.start_diff(ComparisonKind::LoadCommitDiff(id.into()))
        } else {
            self.say("No commit selected", "Не выбран коммит");
        }
    }
    pub(super) fn start_diff(&mut self, kind: ComparisonKind) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let index =
            if self.focus == Pane::Details && matches!(kind, ComparisonKind::LoadCommitDiff(_)) {
                self.file
            } else {
                0
            };
        let mut diff = LogDiff {
            manifest: None,
            index,
            view: RefCell::new(DiffViewState::new(
                DiffLimitState::Loading(String::new()),
                Default::default(),
                None,
            )),
            rx: None,
            writable: false,
            show: false,
            bytes: Default::default(),
            notice: None,
            prompt: None,
            env: WtEnv::from_process(),
            lang: UiLang::En,
        };
        diff.spawn(move || Manifest::read(root, kind).map(Reply::Manifest));
        self.diff = Some(Box::new(diff));
    }
    pub(crate) fn diff_open(&self) -> bool {
        self.diff.as_ref().is_some_and(|d| d.prompt.is_none())
    }
    pub(crate) fn reload_diff(&mut self) {
        if let Some(d) = &mut self.diff {
            d.reload();
        }
    }
    pub(crate) fn active_diff_external_spec(&self) -> Option<[DiffSideSpec; 2]> {
        let diff = self.diff.as_ref()?;
        if diff.prompt.is_some() || diff.rx.is_some() {
            return None;
        }
        diff.manifest.as_ref()?.pair(diff.index)
    }
    #[cfg(test)]
    pub(super) fn diff_ready(&self) -> bool {
        self.diff.as_ref().is_some_and(|d| d.rx.is_none())
    }
    pub(super) fn diff_event(&mut self, event: &Event, selector: bool, l: UiLang) -> LogAction {
        let d = self.diff.as_mut().unwrap();
        d.lang = l;
        if let Event::Key(k) = event
            && k.kind == KeyEventKind::Press
        {
            if d.prompt.is_some() {
                d.prompt_key(*k);
            } else if matches!(k.code, K::Esc | K::F(10) | K::Char('q')) {
                self.diff = None;
            } else if d.rx.is_none() {
                return d.key(*k, selector);
            }
        }
        LogAction::Handled
    }
}
impl LogDiff {
    fn spawn(&mut self, work: impl FnOnce() -> Result<Reply> + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.notice = None;
        self.bytes = Default::default();
        self.writable = false;
        let view = self.view.get_mut();
        *view = DiffViewState::new(
            DiffLimitState::Loading(self.lang.tr("Loading...", "Загрузка...").into()),
            view.prefs,
            None,
        );
        std::thread::spawn(move || {
            let _ = tx.send(work());
        });
    }
    fn reload(&mut self) {
        let Some(m) = self.manifest.clone() else {
            return;
        };
        let (i, prefs, show) = (self.index, self.view.get_mut().prefs, self.show);
        self.spawn(move || m.load(i, prefs, show).map(Reply::File));
    }
    pub(super) fn poll(&mut self) -> bool {
        let Some(rx) = &self.rx else { return false };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(e) => Err(e.into()),
        };
        self.rx = None;
        match result {
            Ok(Reply::Manifest(m)) => {
                self.index = self.index.min(m.files.len().saturating_sub(1));
                self.manifest = Some(Arc::new(m));
                self.reload();
            }
            Ok(Reply::File(data)) => {
                *self.view.get_mut() = data.view;
                self.bytes = data.bytes;
                self.writable = data.writable;
            }
            Err(e) => {
                let v = self.view.get_mut();
                *v = DiffViewState::new(
                    DiffLimitState::Empty(sanitize(&e.to_string())),
                    v.prefs,
                    None,
                );
            }
        }
        true
    }
    fn step(&mut self, delta: isize) {
        let Some(i) = self.index.checked_add_signed(delta) else {
            return;
        };
        if self.manifest.as_ref().is_some_and(|m| i < m.files.len()) {
            self.index = i;
            self.show = false;
            self.reload();
        }
    }
    fn file(&self) -> (&Path, &str) {
        let m = self.manifest.as_ref().unwrap();
        (&m.root, &m.files[self.index].path)
    }
    fn key(&mut self, k: KeyEvent, selector: bool) -> LogAction {
        self.notice = None;
        let l = self.lang;
        let v = self.view.get_mut();
        match k.code {
            K::Down if k.modifiers == M::ALT => self.step(1),
            K::Up if k.modifiers == M::ALT => self.step(-1),
            _ if k.modifiers.intersects(M::ALT | M::CONTROL) => {}
            K::Char('J') => self.step(1),
            K::Char('K') => self.step(-1),
            K::Char('e' | 'u' | 'U') | K::F(8) if !self.writable || selector => {
                self.notice = Some(l.tr("Read-only comparison", "Только для чтения").into())
            }
            K::Char('e') => {
                let line = v.current_right_line();
                let (root, name) = self.file();
                return LogAction::Edit(root.join(name), line);
            }
            K::Char('u' | 'U') | K::F(8) => self.revert(k.code),
            K::Down | K::Char('j') => v.down(),
            K::Up | K::Char('k') => v.up(),
            K::Home => v.home(),
            K::End => v.end(),
            K::PageDown => v.page_down(),
            K::PageUp => v.page_up(),
            K::Left | K::Char('h') => v.pan_left(),
            K::Right | K::Char('l') => v.pan_right(),
            K::Char('v') => self.notice = v.toggle_mode(0, false, l),
            K::Char('w') => v.toggle_word_diff(),
            K::Char('W') => {
                v.prefs.whitespace = v.next_whitespace();
                self.reload();
            }
            K::Enter | K::Char('z')
                if matches!(
                    v.source(),
                    DiffLimitState::TooLarge {
                        hard_capped: false,
                        ..
                    }
                ) =>
            {
                self.show = true;
                self.reload();
            }
            K::Enter | K::Char('z') => {
                v.toggle_fold();
            }
            K::Char('Z') => v.toggle_all_folds(),
            K::Char('+') => v.adjust_context(1),
            K::Char('-') => v.adjust_context(-1),
            K::Char('[' | ']') | K::F(7) => {
                let prev =
                    k.code == K::Char('[') || (k.code == K::F(7) && k.modifiers.contains(M::SHIFT));
                match if prev { v.prev_hunk() } else { v.next_hunk() } {
                    HunkNavOutcome::BoundaryNextFile => self.step(1),
                    HunkNavOutcome::BoundaryPrevFile => self.step(-1),
                    _ => {}
                }
            }
            _ => {}
        }
        LogAction::Handled
    }
    fn title(&self, l: UiLang, t: &Theme) -> String {
        let Some(m) = &self.manifest else {
            return l.tr("Changes", "Изменения").into();
        };
        let Some(f) = m.files.get(self.index) else {
            return l.tr("No changes", "Нет изменений").into();
        };
        let arrow = if t.tier() == Tier::T0 { "->" } else { "→" };
        let left = m
            .before
            .as_deref()
            .map(short)
            .unwrap_or(l.tr("empty", "пусто"));
        let right = m
            .after
            .as_deref()
            .map(short)
            .unwrap_or(l.tr("working tree", "рабочие файлы"));
        let old = f
            .old_path
            .as_ref()
            .map(|p| format!("{p} {arrow} "))
            .unwrap_or_default();
        sanitize(&format!(
            "{old}{} ({}/{})  {left} {arrow} {right}",
            f.path,
            self.index + 1,
            m.files.len()
        ))
    }
    pub fn draw(&self, a: Rect, b: &mut Buffer, t: &Theme, l: UiLang) {
        if a.is_empty() {
            return;
        }

        let title = self.title(l, t);
        let mut inner = Panel::paint(
            Rect {
                height: a.height - 1,
                ..a
            },
            &title,
            true,
            t,
            b,
        );
        let mut v = self.view.borrow_mut();
        if !inner.is_empty() {
            let mode = if DiffLayout::for_width(inner.width, v.prefs.view_mode).split() {
                l.tr("Side-by-side", "Рядом")
            } else {
                l.tr("Unified", "Единый")
            };
            let words = if v.prefs.word_diff {
                l.tr("highlighted", "подсвечены")
            } else {
                l.tr("off", "скрыты")
            };
            let spaces = match v.prefs.whitespace {
                WhitespaceMode::None => l.tr("exact", "учитываются"),
                WhitespaceMode::Trailing => l.tr("ignore trailing", "без хвостовых"),
                WhitespaceMode::All => l.tr("ignore all", "игнорируются"),
                WhitespaceMode::BlankLines => l.tr("ignore blank", "без пустых"),
            };
            let n = v.prefs.context_lines;
            let unit = match l {
                UiLang::Ru => crate::commands::tg_i18n::ru_plural(n, "строка", "строки", "строк"),
                UiLang::En if n == 1 => "line",
                UiLang::En => "lines",
            };
            let status = format!(
                "{mode} · {}: {words} · {}: {spaces} · {}: {n} {unit}",
                l.tr("words", "слова"),
                l.tr("whitespace", "пробелы"),
                l.tr("context", "контекст")
            );
            let status = if t.tier() == Tier::T0 {
                status.replace(" · ", " | ")
            } else {
                status
            };
            b.set_stringn(
                inner.x,
                inner.y,
                &wrap::display(self.notice.as_ref().unwrap_or(&status), t.tier()),
                inner.width as usize,
                t.text(),
            );
            inner.y += 1;
            inner.height -= 1;
        }
        v.draw(inner, true, l, t, b);
        let mut hints = render::hint_entries(l.tr(
            "F7: next · v: view · w: words · F10: close",
            "F7: далее · v: вид · w: слова · F10: закрыть",
        ));
        if self.writable {
            hints.push(HintEntry {
                key: "u",
                label: l.tr("revert hunk", "откатить кусок"),
                priority: 1,
                is_help: false,
            });
            hints.push(HintEntry {
                key: "F8",
                label: if t.tier() == Tier::T0 {
                    l.tr("! revert file", "! откатить файл")
                } else {
                    l.tr("⚠ revert file", "⚠ откатить файл")
                },
                priority: 1,
                is_help: false,
            });
        }
        hints.push(HintEntry {
            key: "?",
            label: l.tr("Help", "Справка"),
            priority: 0,
            is_help: true,
        });
        HintBar::paint(
            Rect::new(a.x, a.bottom() - 1, a.width, 1),
            &hints,
            false,
            t,
            b,
        );
        if let Some(p) = &self.prompt {
            p.draw(a, t, b, l);
        }
    }
}
