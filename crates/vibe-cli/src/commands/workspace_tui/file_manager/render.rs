#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::*;
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::{Role, Theme, worktree_color::WorktreeColorPolicy},
        ui::{DangerModal, active_selection, hit_map::HitTarget},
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
fn keybar_slots(lang: UiLang, keys: &[String; 10], width: u16) -> [(&'static str, u16); 10] {
    use ratatui_core::text::Span;
    let (primary, short) = match lang {
        UiLang::En => (
            [
                "Search", "Menu", "View", "Edit", "Copy", "RenMov", "Mkdir", "Delete", "PullDn",
                "Quit",
            ],
            [
                "Find", "Menu", "View", "Edit", "Copy", "Move", "Dir", "Del", "Bar", "Quit",
            ],
        ),
        UiLang::Ru => (
            [
                "Поиск",
                "Меню",
                "Просм",
                "Правка",
                "Копия",
                "Перен",
                "Папка",
                "Удал",
                "Верх",
                "Выход",
            ],
            [
                "Иск", "Меню", "Вид", "Прав", "Коп", "Пер", "Кат", "Уд", "Верх", "Вых",
            ],
        ),
    };
    let key_widths = keys.each_ref().map(|key| Span::raw(key.as_str()).width());
    let available = usize::from(width).saturating_sub(key_widths.iter().sum());
    let labels = [primary, short]
        .into_iter()
        .find(|labels| labels.iter().map(|&s| Span::raw(s).width()).sum::<usize>() <= available)
        .unwrap_or([""; 10]);
    // If even keys alone overflow, omit whole slots rather than split a key.
    let mut remaining = usize::from(width);
    let mut slots: [(_, u16); 10] = std::array::from_fn(|i| {
        let needed = key_widths[i] + Span::raw(labels[i]).width();
        if needed > remaining {
            return ("", 0);
        }
        remaining -= needed;
        (labels[i], needed as u16)
    });
    if remaining >= 9 {
        for (_, width) in &mut slots[..9] {
            if *width > 0 {
                *width += 1;
            }
        }
    }
    // Reserve oversized cells first, sharing the rest evenly among shorter ones.
    let mut order = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
    order.sort_by_key(|&i| std::cmp::Reverse(slots[i].1));
    let mut space = width;
    let mut count = slots.iter().filter(|slot| slot.1 > 0).count() as u16;
    for i in order {
        if slots[i].1 == 0 {
            break;
        }
        slots[i].1 = slots[i].1.max(space / count);
        space -= slots[i].1;
        count -= 1;
    }
    slots
}
impl FileManagerWidget {
    pub fn draw(
        &mut self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        policy: &WorktreeColorPolicy,
        cache: &DirMetaCache,
        lang: UiLang,
    ) {
        self.lang = lang;
        self.hits.clear();
        if area.is_empty() {
            return;
        }
        if let Modal::Viewer(v) = &self.modal {
            v.draw(area, buf, theme, &mut self.hits);
            return;
        }
        if let Modal::Archive(browser) = &self.modal {
            browser.draw(area, buf, theme, &mut self.hits);
            return;
        }
        if let Modal::Diff(d) = &self.modal {
            d.draw(area, buf, theme, &mut self.hits);
            return;
        }
        let g = theme.glyphs();
        let mut footer = match &self.modal {
            _ if self.cmdline_active => format!("$ {}", self.cmdline.display()),
            Modal::Chord => {
                "q QuickView  i Info  d/z/D Compare  c Chmod  s Symlink  l Hardlink".into()
            }
            Modal::Filter => format!("Filter: {}", self.panes[self.focus].filter),
            Modal::Name { kind, text } => format!(
                "{}: {text}",
                match *kind {
                    b's' => "Quick Search",
                    b'+' => "Select",
                    _ => "Unselect",
                }
            ),
            Modal::Loading(_) => "Reading preview…".into(),
            _ if self.op.is_some() => lang.tr("Working…", "Выполнение…").into(),
            _ if !self.status.is_empty() => {
                if g.wt_stripe.is_ascii() {
                    self.status.replace("CoW ✓", "CoW OK")
                } else {
                    self.status.clone()
                }
            }
            _ if self.panes[self.focus].truncated => "Listing limited to 4096 entries".into(),
            _ => String::new(),
        };
        let hint = self.slot_hint(area);
        if !hint.is_empty() {
            footer = format!("{hint} {footer}");
        }
        if let Some(owner) = &self.owner_banner {
            footer = format!("{owner} {footer}");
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
        let content = Rect::new(area.x, area.y, area.width, area.height - 1 - reserve);
        self.draw_ancestors(content, buf, theme);
        for (i, r) in self.slot_rects(content) {
            let w = r.width;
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
                    if brief { len } else { w - 2 },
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
                    Some(m) if m.readonly => theme.dim(),
                    _ if *dir => theme.accent(),
                    _ => theme.text(),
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
                if pane.cursor == idx && self.focus == i as usize {
                    style = if focused {
                        active_selection(theme)
                    } else {
                        theme.row_selection()
                    };
                    buf.set_style(rect, style);
                }
                let cursor = if pane.cursor == idx && focused {
                    '>'
                } else {
                    ' '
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
                    "/..".into()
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
                        ("Name", _) => label.clone(),
                        ("Size", _) if parent => "UP-DIR".into(),
                        ("Size", _) if *dir => self
                            .dir_sizes
                            .get(path)
                            .map_or_else(|| "<DIR>".into(), |&n| size(n)),
                        ("Size", Some(m)) => size(m.size),
                        ("MTime", Some(m)) => mtime(m.mtime_secs),
                        ("Perms", Some(m)) => perms(m.unix_mode),
                        ("Lnk", Some(m)) => m.nlink.to_string(),
                        _ => String::new(),
                    };
                    buf.set_stringn(cx, rect.y, value, cw as usize, style);
                }
            }
        }
        use crate::commands::tree::tui::ui::{KeyBar, KeyCap, Window};
        use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers};
        let bar = Rect::new(area.x, area.bottom() - 1, area.width, 1);
        let shortcuts = [
            "search", "user", "view", "edit", "copy", "move", "mkdir", "delete", "menu", "quit",
        ]
        .map(|id| self.shortcut(id));
        let mut x = bar.x;
        for (i, (label, width)) in keybar_slots(lang, &shortcuts, bar.width)
            .into_iter()
            .enumerate()
        {
            if width == 0 {
                continue;
            }
            let items = [KeyCap {
                num: &shortcuts[i],
                label,
                target: Some(HitTarget::Key(KeyCode::F(i as u8 + 1), KeyModifiers::NONE)),
                enabled: true,
            }];
            let slot = Rect::new(x, bar.y, width, 1);
            KeyBar { items: &items }.render(slot, buf, theme, Some(&mut self.hits));
            x += width;
        }
        if !footer.is_empty() && area.height >= 2 {
            buf.set_stringn(
                area.x,
                bar.y - 1,
                safe(&footer),
                area.width as usize,
                theme.status_bar(),
            );
        }
        self.draw_dialog(area, buf, theme);
        if let Modal::Panelize(panelize) = &self.modal {
            panelize.draw(area, buf, theme);
        }
        if let Modal::Find(find) = &self.modal {
            self.hits.clear();
            find.draw(area, buf, theme, &mut self.hits);
        }
        if let Modal::Menu(tab, row, paths) = &self.modal {
            if *tab == 8 {
                super::super::slot_engine::actions::draw_action_menu(
                    area,
                    buf,
                    theme,
                    lang,
                    lang.tr("Actions · Files", "Действия · Файлы"),
                    Default::default(),
                    *row,
                );
                return;
            }
            let mut labels = menu::labels_for_lang(*tab, paths, lang);
            if *tab < 6 {
                for label in &mut labels {
                    let id = match label.as_str() {
                        "RenMov" => "move",
                        "Hardlink" => "link",
                        "QuickView" => "preview",
                        "Compare" => "quick.compare",
                        "DiffPair" => "diff",
                        "View" | "Edit" | "Copy" | "Mkdir" | "Delete" | "Chmod" | "Symlink"
                        | "History" | "Hotlist" | "Refresh" | "Info" | "Find" | "Panelize"
                        | "Hidden" | "Agent" => &label.to_ascii_lowercase(),
                        _ => continue,
                    };
                    *label = format!("{label}  {}", self.shortcut(id));
                }
            }
            let title = if *tab < 5 {
                format!("Left File Command Options Right | {}", menu::TITLES[*tab])
            } else {
                menu::TITLES[*tab].into()
            };
            let inner = Window::centered(
                area,
                buf,
                title,
                50.min(area.width),
                (labels.len() + 2).min(area.height as usize) as u16,
                theme,
            );
            let start = (row + 1).saturating_sub(inner.height as usize);
            for (y, label) in labels
                .iter()
                .skip(start)
                .take(inner.height as usize)
                .enumerate()
            {
                buf.set_stringn(
                    inner.x,
                    inner.y + y as u16,
                    safe(label),
                    inner.width as usize,
                    if y + start == *row {
                        theme.selection()
                    } else {
                        theme.text()
                    },
                );
            }
        }
        if let Modal::Danger(paths, flight, state) = &self.modal {
            let (title, items, summary) = history_ux::dialog(paths, flight, lang);
            DangerModal::new(title, items, summary, lang).render(area, buf, theme, state)
        }
    }
}
