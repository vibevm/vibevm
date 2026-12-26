#![deny(unsafe_code)]
use super::{review_ops::ReviewHunk, review_reject::Rollback, *};
use crate::commands::tree::tui::ui::{editor::LineMapKey, system::modal::*};
use ratatui_crossterm::crossterm::event::{
    KeyEvent, KeyModifiers as M, MouseButton, MouseEventKind,
};
use vibe_wt::{
    RepoContext,
    git_client::{self as git, file_changes::CommitMode},
};

pub(super) enum Intent {
    Hunk(ReviewHunk),
    Save(ReviewHunk, bool),
    SaveAll(LineMapKey),
    Reject(Rollback),
    Bulk {
        plan: git::BulkAcceptPlan,
        targets: Vec<git::HunkTarget>,
        dirty: usize,
        key: LineMapKey,
    },
    Move(ReviewHunk, Vec<String>, usize),
    Error,
}
pub(super) struct Popup {
    pub title: String,
    pub rows: Vec<String>,
    pub intent: Intent,
    scroll: usize,
    focus: usize,
    hits: std::cell::RefCell<Vec<Rect>>,
}
impl Popup {
    pub(super) fn new(title: &str, rows: Vec<String>, intent: Intent) -> Self {
        Self {
            title: title.into(),
            rows,
            intent,
            scroll: 0,
            focus: 0,
            hits: Default::default(),
        }
    }
    pub(super) fn save(l: UiLang, intent: Intent) -> Self {
        Self::new(
            l.tr("Save and accept?", "Сохранить и принять?"),
            vec![
                l.tr(
                    "Saves the entire file, then checks the selection again.",
                    "Весь файл будет сохранён, отбор проверен заново.",
                )
                .into(),
            ],
            intent,
        )
    }
}
impl FileEditSession {
    pub(super) fn review_step(&mut self, forward: bool) -> Result<()> {
        let line = self.location().position.line;
        if let Some(target) = self.map_ready()?.next_hunk_line(line, forward) {
            self.jump_line(target);
        }
        Ok(())
    }
    fn popup(&mut self, l: UiLang) -> Result<()> {
        let h = self.current_review()?;
        let mut rows = vec![];
        let lists = self
            .live_git
            .as_ref()
            .is_some_and(|g| g.review_state().changelists);
        let stage = if h.dirty {
            l.tr("unsaved", "не сохранено")
        } else if h.staged() {
            l.tr("staged", "в индексе")
        } else {
            l.tr("unstaged", "вне индекса")
        };
        let mut info = format!("{} {}", l.tr("Line", "Строка"), h.line() + 1);
        if lists && let Some(s) = h.saved.as_ref().and_then(|s| s.list.as_ref()) {
            info.push_str(&match l {
                UiLang::Ru => format!(" · список «{}»", s.name),
                UiLang::En => format!(" · list \"{}\"", s.name),
            });
        }
        rows.push(format!("{info} · {stage}"));
        for (text, range, sign) in [
            (&*self.live.base_text, &h.span.old_lines, "-"),
            (&*self.live.snapshot.to_string(), &h.span.new_lines, "+"),
        ] {
            for line in text.lines().skip(range.start).take(range.len().min(2)) {
                rows.push(format!(
                    "{sign} {}",
                    line.chars()
                        .filter(|c| !c.is_control())
                        .take(50)
                        .collect::<String>()
                ));
            }
        }
        rows.push(
            if h.staged() {
                l.tr("Space: Unstage", "Space: Снять с индекса")
            } else {
                l.tr("Space: Accept", "Space: Принять")
            }
            .to_string()
                + l.tr(" · u: Reject", " · u: Отклонить"),
        );
        rows.push(
            l.tr(
                "[ ]: Prev, next · d: Compare · Esc: Close",
                "[ ]: Предыдущее, следующее · d: Сравнить · Esc: Закрыть",
            )
            .into(),
        );
        if lists {
            rows.push(l.tr("m: Move to list", "m: Перенести в список").into());
        }
        self.review = Some(Popup::new(
            l.tr("Change", "Изменение"),
            rows,
            Intent::Hunk(h),
        ));
        Ok(())
    }
    fn move_menu(&mut self, h: ReviewHunk, l: UiLang) -> Result<()> {
        let (root, f) = self.checked_file()?;
        ensure!(f.mode == CommitMode::Changelists, "Not in changelists mode");
        let p = git::ChangelistStore::new(RepoContext::discover(&root)?.git_common_dir)
            .read_place(&f.place_id)?;
        let names: Vec<_> = p
            .lists
            .into_iter()
            .filter(|s| {
                h.saved
                    .as_ref()
                    .and_then(|v| v.list.as_ref())
                    .is_none_or(|v| v.id != s.id)
            })
            .map(|s| s.name)
            .collect();
        ensure!(!names.is_empty(), "No other lists / Нет других списков");
        self.review = Some(Popup::new(
            l.tr("Move to list", "Перенести в список"),
            names.clone(),
            Intent::Move(h, names, 0),
        ));
        Ok(())
    }
    fn review_diff(&mut self, h: &ReviewHunk, l: UiLang) -> Result<()> {
        let n = self
            .review_hunks()?
            .iter()
            .position(|v| v == h)
            .ok_or_else(|| anyhow::anyhow!("Stale change"))?;
        self.review_anchor = n;
        self.compare =
            Some(self.review_pair(l, &self.live.base_text, &self.live.snapshot.to_string()));
        Ok(())
    }
    pub(super) fn review_pair(
        &self,
        l: UiLang,
        base: &str,
        buffer: &str,
    ) -> file_manager::PairViewer {
        let side = |name: &str, text: &str| file_manager::DiffSideSpec::Snapshot {
            label: name.into(),
            bytes: self.review_view.options.diff_bytes(text),
        };
        let mut prefs = self.review_view.options.diff_prefs();
        prefs.wrap = self.review_view.options.flag("diff_word_wrap") == Some(true);
        file_manager::PairViewer::start_pair(
            side(l.tr("Base", "База"), base),
            side(l.tr("Buffer", "Буфер"), buffer),
            prefs,
        )
    }
    fn review_result(&mut self, result: Result<()>, l: UiLang) {
        if let Err(err) = result {
            self.review = Some(Popup::new(
                l.tr("Review failed", "Ошибка рецензирования"),
                vec![err.to_string()],
                Intent::Error,
            ));
        }
    }
    pub(super) fn review_action(&mut self, id: &str, busy: bool, l: UiLang) {
        let result = (|| {
            if id == "tab.review" {
                self.shell.ribbon.handle(
                    &Event::Key(KeyEvent::new(K::Char('r'), M::ALT)),
                    Instant::now(),
                );
                return Ok(());
            }
            self.poll_map();
            ensure!(!busy, "Worktree busy");
            match id {
                "review.popup" => self.popup(l),
                "review.next" | "review.prev" => self.review_step(id == "review.next"),
                "review.accept.all" => self.accept_all(l),
                "review.reject.all" => self.reject_all(l),
                _ => {
                    let h = self.current_review()?;
                    match id {
                        "review.accept" | "review.accept.next" => {
                            self.accept(&h, id.ends_with(".next"), l)
                        }
                        "review.unstage" => self.unstage(&h),
                        "review.reject" => self.reject(&h, l),
                        "review.move-changelist" => self.move_menu(h, l),
                        _ => anyhow::bail!("Unknown command"),
                    }
                }
            }
        })();
        self.review_result(result, l)
    }
    pub(super) fn review_event(
        &mut self,
        e: &Event,
        busy: bool,
        sink: &dyn HistorySink,
        l: UiLang,
    ) -> bool {
        if self.review.is_none() {
            if self.prompt.is_some() || self.editor.inner() || self.goto_pick.is_some() {
                return false;
            }
            if matches!(e,Event::Key(k) if k.modifiers==(M::ALT|M::SHIFT)&&matches!(k.code,K::Char('r'|'R'|'к'|'К')))
            {
                self.review_action("review.popup", busy, l);
                return true;
            }
            if let Event::Mouse(m) = e
                && m.kind == MouseEventKind::Down(MouseButton::Left)
            {
                let hit = self.live_git.as_ref().and_then(|g| {
                    g.hits
                        .borrow()
                        .iter()
                        .find(|(_, x, y, c)| {
                            *y == m.row
                                && (*x == m.column
                                    || c.is_some_and(|v| (v..v + 3).contains(&m.column)))
                        })
                        .copied()
                });
                if let Some((line, x, _, _)) = hit {
                    self.jump_line(line);
                    if m.column == x {
                        self.review_action("review.popup", busy, l);
                    } else if !busy {
                        let result = self.current_review().and_then(|h| self.toggle_review(&h));
                        self.review_result(result, l);
                    }
                    return true;
                }
            }
            return false;
        }
        let p = self.review.as_mut().unwrap();
        let mut code = match e {
            Event::Key(k) => k.code,
            Event::Mouse(m) if m.kind == MouseEventKind::Down(MouseButton::Left) => {
                let Some(i) = p
                    .hits
                    .borrow()
                    .iter()
                    .position(|r| r.contains((m.column, m.row).into()))
                else {
                    return true;
                };
                p.focus = i;
                K::Enter
            }
            _ => return true,
        };
        if let Intent::Bulk { dirty, .. } = &p.intent {
            let count = 2 + usize::from(*dirty > 0);
            match code {
                K::Left | K::BackTab => {
                    p.focus = (p.focus + count - 1) % count;
                    return true;
                }
                K::Right | K::Tab => {
                    p.focus = (p.focus + 1) % count;
                    return true;
                }
                K::Enter if p.focus == count - 1 => code = K::Esc,
                K::Enter if p.focus == 1 => code = K::Char('s'),
                _ => {}
            }
        }
        let mut p = self.review.take().unwrap();
        if code == K::Esc {
            return true;
        }
        let result = (|| {
            ensure!(!busy, "Worktree busy");
            match (&mut p.intent, code) {
                (Intent::Hunk(h), code) => {
                    self.validate_review(h)?;
                    match code {
                        K::Char(' ') if h.staged() => return self.unstage(h),
                        K::Char(' ') => return self.accept(h, false, l),
                        K::Char('u') => return self.reject(h, l),
                        K::Char(']' | '[') => {
                            self.review_step(code == K::Char(']'))?;
                            return self.popup(l);
                        }
                        K::Char('d') => return self.review_diff(h, l),
                        K::Char('m')
                            if self
                                .live_git
                                .as_ref()
                                .is_some_and(|g| g.review_state().changelists) =>
                        {
                            return self.move_menu(h.clone(), l);
                        }
                        _ => {}
                    }
                }
                (Intent::Error, K::Enter) => return Ok(()),
                (Intent::Move(h, names, i), K::Enter) => {
                    return self.move_to_changelist(h, &names[*i]);
                }
                (Intent::Move(_, names, i), K::Down | K::Up) => {
                    *i = if code == K::Up {
                        (*i + names.len() - 1) % names.len()
                    } else {
                        (*i + 1) % names.len()
                    };
                    p.scroll = i.saturating_sub(3);
                }
                (Intent::Bulk { dirty, key, .. }, K::Char('s' | 'S')) if *dirty > 0 => {
                    self.review = Some(Popup::save(l, Intent::SaveAll(key.clone())));
                    return Ok(());
                }
                (_, K::Enter) => {
                    return match p.intent {
                        Intent::Save(h, n) => self.saved_accept(h, n, busy, sink, l),
                        Intent::SaveAll(key) => {
                            ensure!(self.map_ready()?.key == key, "Stale selection");
                            self.checked_file()?;
                            self.save(busy, sink, l)?;
                            self.refresh_line_map_now();
                            self.accept_all(l)
                        }
                        Intent::Reject(r) => self.finish_reject(r, l),
                        Intent::Bulk {
                            plan, targets, key, ..
                        } => {
                            ensure!(self.map_ready()?.key == key, "Stale selection");
                            self.confirm_all(plan, targets)
                        }
                        _ => Ok(()),
                    };
                }
                (_, K::Down) => p.scroll += 1,
                (_, K::Up) => p.scroll = p.scroll.saturating_sub(1),
                _ => {}
            }
            self.review = Some(p);
            Ok(())
        })();
        self.review_result(result, l);
        true
    }
    pub(super) fn draw_review(&self, area: Rect, b: &mut Buffer, t: &Theme, l: UiLang) {
        let Some(p) = &self.review else { return };
        let mut placement = ModalPlacement::Centered;
        let kind = match &p.intent {
            Intent::Hunk(h) => {
                let hit = self.live_git.as_ref().and_then(|g| {
                    g.hits
                        .borrow()
                        .iter()
                        .find(|(row, ..)| *row == h.line())
                        .copied()
                });
                let (_, x, y, _) = hit.unwrap_or((0, area.x + 3, area.y + 3, None));
                placement = ModalPlacement::Anchored {
                    anchor_x: x + 2,
                    anchor_y: y,
                    prefer_below: true,
                };
                ModalKind::Message
            }
            Intent::Reject(_) => ModalKind::Danger,
            Intent::Error => ModalKind::Message,
            Intent::Move(..) => ModalKind::List,
            _ => ModalKind::Confirm,
        };
        let mut blocks: Vec<_> = p
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                if matches!(&p.intent,Intent::Move(_,_,n) if i==*n) {
                    ModalBlock::Heading(r)
                } else {
                    ModalBlock::Paragraph(r)
                }
            })
            .collect();
        let mut buttons = vec![];
        if let Intent::Bulk { dirty, .. } = &p.intent {
            let mut add = |label| {
                buttons.push(ModalButton {
                    label,
                    enabled: true,
                    destructive: false,
                })
            };
            add(l.tr("Accept", "Принять"));
            if *dirty > 0 {
                add(l.tr("Save and accept", "Сохранить и принять"));
            }
            add(l.tr("Cancel", "Отмена"));
        } else if !matches!(p.intent, Intent::Hunk(_)) {
            blocks.push(ModalBlock::Note(l.tr(
                "Enter: Confirm   Esc: Cancel",
                "Enter: Подтвердить   Esc: Отмена",
            )));
        }
        let spec = ModalSpec {
            kind,
            title: &p.title,
            blocks,
            buttons,
            focused_button: p.focus,
            max_width: 60,
            max_height: 20,
            hint_entries: vec![],
        };
        *p.hits.borrow_mut() = Modal::paint_placed(area, &spec, p.scroll, placement, t, b).buttons;
    }
}
