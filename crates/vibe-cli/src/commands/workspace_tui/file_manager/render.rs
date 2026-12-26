#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::*;
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::{Role, Theme, worktree_color::WorktreeColorPolicy},
        ui::{
            hit_map::HitTarget,
            system::{cursor::*, hint_bar::*, wrap},
        },
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect};
pub(super) fn safe(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect()
}
fn size(bytes: u64) -> String {
    if bytes < 10_000 {
        return bytes.to_string();
    }
    let (shift, unit) = if bytes >= 1 << 30 {
        (30, "G")
    } else if bytes >= 1 << 20 {
        (20, "M")
    } else {
        (10, "K")
    };
    format!("{}{unit}", bytes >> shift)
}
fn mtime(seconds: u64) -> String {
    // March-based Gregorian years, grouped into 400-year eras.
    let days = seconds / 86400 + 719468;
    let d = days % 146097;
    let y = (d - d / 1460 + d / 36524 - d / 146096) / 365;
    let doy = d - (365 * y + y / 4 - y / 100);
    let m = (5 * doy + 2) / 153;
    let day = doy - (153 * m + 2) / 5 + 1;
    let month = (m + 2) % 12 + 1;
    let year = days / 146097 * 400 + y + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}",
        seconds / 3600 % 24,
        seconds / 60 % 60
    )
}
fn perms(mode: u32) -> String {
    let mut text = String::from(match mode & 0o170000 {
        0o040000 => "d",
        0o120000 => "l",
        _ => "-",
    });
    for (i, c) in "rwxrwxrwx".chars().enumerate() {
        text.push(if mode & (0o400 >> i) != 0 { c } else { '-' });
    }
    text
}
impl FileManagerWidget {
    fn draw_hints(&mut self, bar: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers};
        let shortcuts = [
            "search", "user", "view", "edit", "copy", "move", "mkdir", "delete", "menu", "quit",
        ]
        .map(|id| self.shortcut(id));
        let labels = match lang {
            UiLang::En => [
                "Search", "Menu", "View", "Edit", "Copy", "Move", "Mkdir", "Delete", "PullDn",
                "Quit",
            ],
            UiLang::Ru => [
                "Поиск",
                "Меню",
                "Просмотр",
                "Правка",
                "Копировать",
                "Перенести",
                "Папка",
                "Удалить",
                "Верх",
                "Выход",
            ],
        };
        let compact = match lang {
            UiLang::En => [
                "Find", "Menu", "View", "Edit", "Copy", "Move", "Dir", "Del", "Pull", "Quit",
            ],
            UiLang::Ru => [
                "Най.",
                "Меню",
                "Вид",
                "Ред.",
                "Коп.",
                "Пер.",
                "Кат.",
                "Уд.",
                "Верх",
                "Выход",
            ],
        };
        let slots: Vec<_> = shortcuts
            .into_iter()
            .enumerate()
            .map(|(i, key)| (key, labels[i], compact[i]))
            .collect();
        for item in McKeyBar::paint(bar, &slots, theme, buf) {
            let key = KeyCode::F(item.original_index as u8 + 1);
            self.hits.push(
                Rect::new(item.x, bar.y, item.width, 1),
                HitTarget::Key(key, KeyModifiers::NONE),
            );
        }
    }
    pub fn draw(
        &mut self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        policy: &WorktreeColorPolicy,
        cache: &DirMetaCache,
        lang: UiLang,
    ) {
        self.draw_with_owner(area, buf, theme, policy, cache, lang, None);
    }
    pub(in crate::commands::workspace_tui) fn draw_with_owner(
        &mut self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        policy: &WorktreeColorPolicy,
        cache: &DirMetaCache,
        lang: UiLang,
        owner_hints: Option<Rect>,
    ) {
        self.lang = lang;
        self.hits.clear();
        if area.is_empty() {
            return;
        }
        if let Modal::Viewer(v) = &self.modal {
            v.draw(
                area,
                buf,
                theme,
                &mut self.hits,
                lang,
                &self.viewer_keys,
                owner_hints,
            );
            return;
        }
        if let Modal::Archive(browser) = &self.modal {
            browser.draw(area, buf, theme, &mut self.hits, lang);
            return;
        }
        if let Modal::Diff(d) = &self.modal {
            d.draw(area, buf, theme, &mut self.hits, lang);
            return;
        }
        let g = theme.glyphs();
        let mut footer = match &self.modal {
            _ if self.cmdline_active => format!("$ {}", self.cmdline.display()),
            Modal::Chord => {
                lang.tr("q QuickView  i Info  d/z/D Compare  c Chmod  s Symlink  l Hardlink","q Просмотр  i Сведения  d/z/D Сравнить  c Права  s Симв. ссылка  l Жёсткая ссылка").into()
            }
            Modal::Filter => format!(
                "{}: {}",
                lang.tr("Filter", "Фильтр"),
                self.panes[self.focus].filter
            ),
            Modal::Name { kind, text } => format!(
                "{}: {text}",
                match *kind {
                    b's' => lang.tr("Quick Search", "Быстрый поиск"),
                    b'+' => lang.tr("Select", "Выбрать"),
                    _ => lang.tr("Unselect", "Снять выбор"),
                }
            ),
            Modal::Loading(_) => lang.tr("Reading preview…", "Чтение файла…").into(),
            _ if self.op.is_some() => lang.tr("Working…", "Выполнение…").into(),
            _ if !self.status.is_empty() => {
                if g.wt_stripe.is_ascii() {
                    self.status.replace("CoW ✓", "CoW OK")
                } else {
                    self.status.clone()
                }
            }
            _ if self.panes[self.focus].truncated => lang.tr("Listing limited to 4096 entries","Показаны только первые 4096 записей").into(),
            _ => String::new(),
        };
        let hint = self.slot_hint(area);
        if !hint.is_empty() {
            footer = format!("{hint} {footer}");
        }
        if let Some(progress) = &self.delete_progress
            && !progress.deleting.load(Relaxed)
        {
            let done = progress.done.load(std::sync::atomic::Ordering::Acquire);
            let total = progress.total.load(Relaxed);
            footer = match lang {
                UiLang::Ru => {
                    format!("Сохранение в локальную историю: {done}/{total} (Esc отмена)")
                }
                _ => format!("Saving to Local History: {done}/{total} (Esc cancel)"),
            };
        }
        let reserve = u16::from(!footer.is_empty() && area.height >= 2);
        let content = Rect::new(
            area.x,
            area.y,
            area.width,
            area.height - u16::from(owner_hints.is_none()) - reserve,
        );
        self.draw_ancestors(content, buf, theme);
        for (i, r) in self.slot_rects(content) {
            let Some(panel_view::Columns(cols, height)) = self.frame(i as usize, r, buf, theme)
            else {
                continue;
            };
            let pane = &self.panes[i as usize];
            let focused = self.host_focused && self.focus == i as usize;
            let start = (pane.cursor + 1).saturating_sub(pane.page);
            for (y, (idx, (path, dir))) in pane
                .visible()
                .enumerate()
                .skip(start)
                .take(pane.page)
                .enumerate()
            {
                let brief = pane.page > height;
                let (left, len, _) = cols[y / height];
                let rect = Rect::new(
                    left,
                    area.y + 2 + (y % height) as u16,
                    if brief {
                        len
                    } else {
                        r.right() - left - (left - r.x)
                    },
                    1,
                );
                self.hits.push(
                    rect,
                    HitTarget::Row {
                        pane: i as u8,
                        index: idx,
                    },
                );
                let meta = pane.meta.get(path);
                let mut style = match meta {
                    Some(m) if m.broken_link => theme.danger(),
                    Some(m) if m.is_symlink => theme.warning(),
                    Some(m) if m.executable && !dir => theme.success(),
                    Some(m) if m.readonly || m.ignored => theme.dim(),
                    _ => theme.panel_body(focused),
                };
                let mut prefix = String::new();
                let mut branch = String::new();
                if let Some(row) = cache.peek(path) {
                    if row.git_common_dir.is_some() {
                        prefix.push_str(g.wt_stripe);
                        style = theme.worktree_accent(
                            row.rainbow_slot.unwrap_or(0),
                            u8::from(row.parent_family_id.is_some()),
                            policy,
                        );
                        if let Some(b) = &row.worktree_branch {
                            branch = format!(" [{}]", safe(b));
                        }
                    }
                    if row.vibe_coord.is_some() {
                        prefix.push_str(g.vibe_folder);
                        if branch.is_empty() {
                            style = theme.badge(Role::VibeOrange)
                        }
                    }
                }
                let mark = if pane.marks.contains(path) { '*' } else { ' ' };
                let selected = pane.cursor == idx;
                if selected {
                    let state = if focused {
                        CursorState::Active
                    } else {
                        CursorState::Inactive
                    };
                    paint_row_bg(rect, state, theme, buf);
                    style = if focused {
                        theme.cursor_active()
                    } else {
                        theme.cursor_inactive()
                    };
                }
                let cursor = if selected && focused && theme.tier().uses_ascii_frames() {
                    ">"
                } else {
                    " "
                };
                let parent = idx == 0
                    && pane.filter.is_empty()
                    && (pane.panelized || pane.root.parent() == Some(path));
                let name = if pane.panelized && !parent {
                    safe(
                        &path
                            .strip_prefix(&pane.root)
                            .unwrap_or(path)
                            .display()
                            .to_string(),
                    )
                } else {
                    safe(&path.file_name().unwrap_or_default().to_string_lossy())
                };
                let label = if parent {
                    format!("{cursor}/..")
                } else {
                    format!(
                        "{cursor}{mark}{prefix}{name}{}{branch}",
                        if *dir { "/" } else { "" }
                    )
                };
                // Find results without metadata can use the empty detail columns.
                if pane.panelized && !parent && !brief && meta.is_none() {
                    buf.set_stringn(rect.x, rect.y, label, rect.width as usize, style);
                    continue;
                }
                for &(cx, cw, col) in &cols {
                    if brief && cx != left {
                        continue;
                    }
                    let value = match (col, meta) {
                        ("Name", _) => wrap::truncate_tail(&label, cw.into(), theme.tier()),
                        ("Size", _) if parent => lang.tr("UP-DIR", "НАВЕРХ").into(),
                        ("Size", _) if *dir => self
                            .dir_sizes
                            .get(path)
                            .map_or_else(|| lang.tr("<DIR>", "<ПАПКА>").into(), |&n| size(n)),
                        ("Size", Some(m)) => size(m.size),
                        ("MTime", Some(m)) => mtime(m.mtime_secs),
                        ("Perms", Some(m)) => perms(m.unix_mode),
                        ("Lnk", Some(m)) => m.nlink.to_string(),
                        _ => String::new(),
                    };
                    let offset = if matches!(col, "Size" | "MTime") {
                        cw.saturating_sub(ratatui_core::text::Span::raw(&value).width() as u16)
                    } else {
                        0
                    };
                    buf.set_stringn(cx + offset, rect.y, value, cw as usize, style);
                }
            }
        }

        let bar_y = area.bottom() - u16::from(owner_hints.is_none());
        if owner_hints.is_none() || self.host_focused {
            let bar = owner_hints.unwrap_or(Rect::new(area.x, bar_y, area.width, 1));
            self.draw_hints(bar, buf, theme, lang);
        }
        if reserve > 0 {
            buf.set_stringn(
                area.x,
                bar_y - 1,
                wrap::truncate_head(
                    &wrap::display(&safe(footer.trim_end()), theme.tier()),
                    area.width.into(),
                    theme.tier(),
                ),
                area.width as usize,
                theme.status_bar(),
            );
        }
        self.draw_dialog(area, buf, theme);
        if let Modal::Panelize(panelize) = &self.modal {
            panelize.draw(area, buf, theme, &mut self.hits, lang);
        }
        if let Modal::Find(find) = &self.modal {
            self.hits.clear();
            find.draw(area, buf, theme, &mut self.hits, lang);
        }
        self.draw_overlay(area, buf, theme);
        if self.comparison.active() {
            self.hits.clear();
            self.comparison.draw(area, buf, theme, lang);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tree::tui::{
        settings::{TreeSettings, ui_prefs::read_ui_prefs},
        theme::{PaletteName, Tier},
    };
    fn draw(w: &mut FileManagerWidget, t: &Theme) -> Buffer {
        let area = Rect::new(0, 0, 120, 24);
        let mut b = Buffer::empty(area);
        let prefs = TreeSettings::new().load();
        w.draw(
            area,
            &mut b,
            t,
            &read_ui_prefs(&prefs).1.into(),
            &DirMetaCache::default(),
            UiLang::Ru,
        );
        b
    }
    fn text(b: &Buffer) -> String {
        b.content.iter().map(|c| c.symbol()).collect()
    }
    #[test]
    fn remembered_cursor_is_calm_and_only_mono_has_pointer() {
        let mut w = FileManagerWidget::new(
            FileManagerMode::DualPane,
            "/left".into(),
            Some("/right".into()),
        );
        for p in &mut w.panes {
            p.update(vec![(p.root.join("a"), false)], false);
            p.view = pane::PaneViewMode::Long;
        }
        for tier in [Tier::T0, Tier::T3] {
            let t = Theme::new(PaletteName::MisanthropicDark, tier);
            let b = draw(&mut w, &t);
            let frame = text(&b);
            for header in ["Имя", "Размер", "Изменён", "Права", "Ссылки", "НАВЕРХ"]
            {
                assert!(frame.contains(header), "{header}");
            }
            assert_eq!(b[(2, 3)].symbol() == ">", tier == Tier::T0);
            assert_ne!(b[(62, 3)].symbol(), ">");
            for x in 2..58 {
                assert_eq!(Some(b[(x, 3)].bg), t.cursor_active().bg);
                assert_eq!(Some(b[(x + 60, 3)].bg), t.cursor_inactive().bg);
            }
        }
    }
    #[test]
    fn russian_mono_chrome_and_empty_prompt() {
        let mut w = FileManagerWidget::new(FileManagerMode::SinglePane, "/files".into(), None);
        let t = Theme::new(PaletteName::MisanthropicDark, Tier::T0);
        w.menu(5);
        let frame = text(&draw(&mut w, &t));
        for s in [
            "Меню пользователя",
            "Просмотр",
            "Правка",
            "Агент",
            "Обновить",
            "Слот",
        ] {
            assert!(frame.contains(s), "{s}");
        }
        w.modal = Modal::Mkdir(Prompt::new(String::new()));
        let frame = text(&draw(&mut w, &t));
        assert!(frame.contains("Укажите путь") && !frame.contains("Enter:"));
        w.modal = Modal::Viewer(viewer::Viewer::from_bytes("a".into(), b"abc".to_vec()));
        let frame = text(&draw(&mut w, &t));
        for s in ["Стр.", "[ТЕКСТ]", "Перенос", "Поиск", "Закрыть", " | "]
        {
            assert!(frame.contains(s), "{s}");
        }
        assert!(!frame.contains("·"));
    }
}

#[test]
fn separate_file_actions_and_pulldown() {
    let mut files = FileManagerWidget::new(FileManagerMode::DualPane, "/tmp".into(), None);
    for lang in [UiLang::En, UiLang::Ru] {
        for width in [120, 80, 64] {
            let mut buf = Buffer::empty(Rect::new(0, 0, width, 1));
            files.draw_hints(buf.area, &mut buf, &Theme::default(), lang);
            let row: String = buf.content.iter().map(|c| c.symbol()).collect();
            let words: Vec<_> = row
                .replace(": ", "")
                .split_whitespace()
                .map(str::to_owned)
                .collect();
            assert_eq!(words.len(), 10, "{row}");
            assert!(words[1].ends_with(lang.tr("Menu", "Меню")), "{row}");
            assert!(words[8].contains(lang.tr("Pull", "Верх")), "{row}");
        }
    }
}
