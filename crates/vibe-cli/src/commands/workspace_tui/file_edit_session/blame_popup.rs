#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::ui::{diff::blame::BlameGutterRow as Row, system::modal::*};
use file_manager::{DiffSideSpec, PairViewer};
use ratatui_crossterm::crossterm::event::{MouseButton, MouseEventKind};
use vibe_wt::git_client::blame::BlameTarget;
pub(super) struct Detail {
    pub row: Row,
    line: Option<usize>,
    number: Option<usize>,
    choice: usize,
}
impl Detail {
    pub(super) fn new(row: Row, line: Option<usize>, number: Option<usize>) -> Self {
        Self {
            row,
            line,
            number,
            choice: 0,
        }
    }
    pub(super) fn actions(&self, l: UiLang) -> Vec<&'static str> {
        if self.row.oid.is_some() {
            vec![
                l.tr("Copy commit hash", "Копировать хеш"),
                l.tr("Commit diff", "Изменения коммита"),
                l.tr("Blame parent", "Авторство до коммита"),
                l.tr("Ignore revision", "Игнорировать ревизию"),
                l.tr("Open in Git Log", "Открыть в журнале Git"),
            ]
        } else if self.line.is_some() {
            vec![l.tr("Check deletion", "Проверить удаление")]
        } else {
            vec![]
        }
    }
    fn paint(
        &self,
        a: Rect,
        b: &mut Buffer,
        t: &Theme,
        l: UiLang,
        (anchor_x, anchor_y): (u16, u16),
    ) {
        let mut blocks = vec![ModalBlock::Heading(&self.row.author)];
        if let Some(oid) = &self.row.oid {
            blocks.push(ModalBlock::Paragraph(oid));
            blocks.push(ModalBlock::Paragraph(&self.row.date));
        }
        if let Some(s) = &self.row.summary {
            blocks.push(ModalBlock::Paragraph(s));
        }
        if self.row.latest {
            blocks.push(ModalBlock::Note(l.tr(
                "* — newest commit in file",
                "* — самый новый коммит в файле",
            )));
        }
        let labels: Vec<_> = self
            .actions(l)
            .iter()
            .enumerate()
            .map(|(i, x)| {
                format!(
                    "{} {}. {x}",
                    if i == self.choice { ">" } else { " " },
                    i + 1
                )
            })
            .collect();
        for label in &labels {
            blocks.push(ModalBlock::Paragraph(label));
        }
        blocks.push(ModalBlock::Note(l.tr(
            "Enter: Select · Esc: Close",
            "Enter: Выбрать · Esc: Закрыть",
        )));
        let title = match self.number {
            Some(n) if l == UiLang::Ru => format!("Авторство строки {n}"),
            Some(n) => format!("Line {n} blame"),
            None => l.tr("Line authorship", "Авторство строки").into(),
        };
        let spec = ModalSpec {
            kind: ModalKind::Message,
            title: &title,
            blocks,
            buttons: vec![],
            focused_button: 0,
            max_width: 66,
            max_height: 22,
            hint_entries: vec![],
        };
        // M1 reserves a one-cell margin. On narrow screens composite the
        // frame flush left instead of exposing a single gutter digit.
        let left = anchor_x.saturating_add(Modal::measure(a, &spec, t).outer.width) >= a.right();
        let mut scratch = left.then(|| Buffer::empty(a));
        let layout = Modal::paint_placed(
            a,
            &spec,
            0,
            ModalPlacement::Anchored {
                anchor_x: if left { a.x } else { anchor_x },
                anchor_y,
                prefer_below: true,
            },
            t,
            scratch.as_mut().unwrap_or(b),
        );
        if let Some(frame) = scratch {
            let r = layout.outer;
            for y in r.y..r.bottom() {
                for x in 0..r.width {
                    b[(a.x + x, y)] = frame[(r.x + x, y)].clone();
                }
            }
        }
    }
}
impl WorkspaceApp {
    pub(in super::super) fn draw_blame(&mut self, a: Rect, b: &mut Buffer) {
        if let Some(p) = &self.blame.diff {
            p.draw(a, b, &self.theme, &mut self.mouse.hits, self.lang);
        }
        if self.blame.log {
            self.log.draw(a, b, &self.theme, self.lang);
        }
        if let Some(d) = &self.blame.detail {
            d.paint(a, b, &self.theme, self.lang, self.blame.anchor);
        }
    }
    fn blame_action(&mut self, d: Detail) {
        let Some(mut req) = self.blame.request.clone() else {
            return;
        };
        let Some(oid) = d.row.oid.clone() else {
            if let Some(n) = d.line
                && let BlameTarget::Revision(base) = req.target
            {
                req.target = BlameTarget::ReverseRange {
                    base,
                    tip: "HEAD".into(),
                };
                self.blame.reverse = Some(n);
                self.blame.ticket = Some(self.blame.service.request(req));
                self.blame.detail = Some(d);
            }
            return;
        };
        match d.choice {
            0 => {
                if clipboard::copy(&oid, clipboard::ClipboardMode::current()).is_err() {
                    self.blame_toast(self.lang.tr("Copy failed", "Не удалось скопировать").into());
                }
            }
            1 => {
                let side = |rev: String| DiffSideSpec::Revision {
                    worktree_root: req.root.clone(),
                    label: rev.clone(),
                    rel_path: req.path.to_string_lossy().into(),
                    rev,
                };
                self.blame.diff = Some(PairViewer::start_pair(
                    side(format!("{oid}^")),
                    side(oid),
                    Default::default(),
                ));
            }
            2 => {
                req.target = BlameTarget::Revision(format!("{oid}^"));
                self.blame.start(req);
            }
            3 => {
                req.options.ignore_revs.push(oid);
                self.blame.start(req);
            }
            4 => {
                self.log.jump_blame(req.root, oid);
                self.blame.log = true;
            }
            _ => {}
        }
    }
    pub(in super::super) fn blame_event(&mut self, e: &Event) -> bool {
        if let Event::Mouse(m) = e
            && matches!(m.kind, MouseEventKind::Down(MouseButton::Left))
        {
            self.blame.anchor = (m.column, m.row);
        }
        if matches!(e,Event::Key(k) if k.code==K::Esc) && self.blame.ticket.is_some() {
            self.blame.cancel();
            self.blame.viewer_map = None;
            self.blame.reverse = None;
            self.flash = None;
            return true;
        }
        if let Some(mut d) = self.blame.detail.take() {
            let count = d.actions(self.lang).len();
            if let Event::Key(k) = e {
                match k.code {
                    K::Esc => return true,
                    K::Up => d.choice = d.choice.saturating_sub(1),
                    K::Down => d.choice = (d.choice + 1).min(count.saturating_sub(1)),
                    K::Enter if count > 0 => {
                        self.blame_action(d);
                        return true;
                    }
                    K::Char(c) if c.is_ascii_digit() => {
                        let i = c as usize - '0' as usize;
                        if (1..=count).contains(&i) {
                            d.choice = i - 1;
                            self.blame_action(d);
                            return true;
                        }
                    }
                    _ => {}
                }
            }
            self.blame.detail = Some(d);
            return true;
        }
        if self.blame.log {
            if matches!(e,Event::Key(k) if k.code==K::Esc) {
                self.blame.log = false;
            } else {
                self.log.handle(e, true, self.lang);
            }
            return true;
        }
        if let Some(p) = &mut self.blame.diff {
            match e {
                Event::Key(k) if p.handle_key(*k) => self.blame.diff = None,
                Event::Mouse(m) => {
                    p.mouse(*m);
                }
                _ => {}
            }
            self.sync_blame();
            return true;
        }
        if let Event::Mouse(m) = e
            && matches!(m.kind, MouseEventKind::Down(MouseButton::Left))
        {
            if let Some(s) = &self.file_edit {
                if s.compare.is_none()
                    && s.review.is_none()
                    && !s.external_pending()
                    && s.blame_visible()
                    && let Some((rect, n, row)) = s
                        .blame
                        .hits
                        .iter()
                        .find(|(r, ..)| r.contains((m.column, m.row).into()))
                {
                    self.blame.anchor = (rect.right() + 1, rect.y);
                    self.blame.detail = Some(Detail::new(
                        row.clone(),
                        (s.original() && row.uncommitted).then_some(*n),
                        Some(n + 1),
                    ));
                    return true;
                }
            } else if self.active == Screen::Files
                && let Some(v) = self.files.viewer_mut()
                && v.click_blame(v.blame_area.get(), m.column, m.row)
            {
                self.sync_blame();
                return true;
            }
        }
        false
    }
}
