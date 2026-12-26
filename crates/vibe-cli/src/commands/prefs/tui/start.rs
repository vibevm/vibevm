#![deny(unsafe_code)]
use super::{settings::localized_page_name, state::PrefsApp};
use crate::commands::tree::tui::theme::Role;
use ratatui_core::{buffer::Buffer, layout::Rect};
impl PrefsApp {
    pub(super) fn first_leaf(&self, id: &str) -> Option<String> {
        fn find<'a>(
            nodes: &'a [super::registry::PageNode],
            id: &str,
        ) -> Option<&'a super::registry::PageNode> {
            nodes.iter().find_map(|n| {
                if n.id == id {
                    Some(n)
                } else {
                    find(&n.children, id)
                }
            })
        }
        let tree = self.registry.tree(self.ctx.has_project);
        let mut n = find(&tree, id)?;
        while n.is_group {
            n = n.children.first()?;
        }
        Some(n.id.clone())
    }
    pub(super) fn selected_leaf(&self) -> Option<String> {
        let row = self.selected_row()?;
        if row.is_openable() {
            Some(row.id.clone())
        } else {
            self.first_leaf(&row.id)
        }
    }
    pub(super) fn parent(&self) -> Option<&str> {
        let id = self.open_page.as_deref()?;
        self.registry
            .pages()
            .iter()
            .find(|p| p.id == id)?
            .parent_id
            .as_deref()
    }
    fn name(&self, id: &str) -> &str {
        self.registry
            .pages()
            .iter()
            .find(|p| p.id == id)
            .map_or("", |p| localized_page_name(id, &p.display_name, self.lang))
    }
    pub(crate) fn group(&self) -> &str {
        self.name(self.parent().unwrap_or_default())
    }
    pub(crate) fn page_name(&self) -> &str {
        self.name(self.open_page.as_deref().unwrap_or_default())
    }
    pub(super) fn dirty_count(&self) -> usize {
        self.agents.dirty
            + self.vibemux.dirty()
            + self.form.as_ref().map_or(0, |f| f.change_count())
    }
}
pub(super) fn language(r: Rect, b: &mut Buffer, a: &PrefsApp) {
    let (l, t) = (a.lang, &a.theme);
    let choice = a
        .form
        .as_ref()
        .and_then(|f| f.focused_field())
        .map(|field| field.control.current_value());
    let selected = choice
        .as_ref()
        .and_then(toml::Value::as_str)
        .unwrap_or(l.tr("en", "ru"));
    if r.height > 3 {
        b.set_style(Rect::new(r.x, r.y + 3, r.width, 1), t.surface_raised());
    }
    let mut put = |y: u16, x: u16, text: &str, style| {
        if y < r.height && x < r.width {
            let text = crate::commands::tree::tui::ui::system::wrap::display(text, t.tier());
            b.set_stringn(r.x + x, r.y + y, text, usize::from(r.width - x), style);
        }
    };
    put(
        1,
        2,
        l.tr(
            "Interface and hints. Terminal command names are not translated.",
            "Язык интерфейса и подсказок. Имена команд в терминале не переводятся.",
        ),
        t.role_fg(Role::Subtext),
    );
    let col = if r.width > 74 { 33 } else { 21 };
    put(3, 0, "▌", t.settings_accent());
    put(
        3,
        2,
        l.tr("Interface language", "Язык интерфейса"),
        t.role_fg_bold(Role::Text),
    );
    let mut x = col;
    for (value, label) in [
        ("ru", l.tr("Русский", "русский")),
        ("en", "English"),
        ("auto", l.tr("System default", "как в системе")),
    ] {
        let (mark, style) = if selected == value {
            ("●", t.role_fg_bold(Role::Text))
        } else {
            ("○", t.role_fg(Role::Subtext))
        };
        put(3, x, &format!("{mark} {label}"), style);
        x += label.chars().count() as u16 + 5;
    }
    put(5, 2, l.tr("Date format", "Формат дат"), t.text());
    put(
        5,
        col,
        l.tr(" Dec 25 14:32 ▾ ", " 25 дек 14:32 ▾ "),
        t.surface_band(),
    );
    put(6, 2, l.tr("Key names", "Названия клавиш"), t.text());
    put(
        6,
        col,
        l.tr(" Latin letters (U) ▾ ", " русские буквы рядом (Г / U) ▾ "),
        t.surface_band(),
    );
    put(
        9,
        2,
        l.tr("RECENT CHANGES", "НЕДАВНО МЕНЯЛИ"),
        t.role_fg_bold(Role::Iris),
    );
    if a.recent.is_empty() {
        put(
            10,
            2,
            l.tr("No changes this session", "В этом сеансе изменений нет"),
            t.dim(),
        );
    }
    for (i, id) in a.recent.iter().enumerate() {
        put(10 + i as u16, 2, a.name(id), t.text());
    }
    if r.height < 19 {
        put(
            r.height.saturating_sub(1),
            2,
            l.tr("Layer: L1", "Слой: L1"),
            t.dim(),
        );
        return;
    }
    put(
        14,
        2,
        l.tr("FREQUENT SEARCHES", "ЧАСТО ИЩУТ"),
        t.role_fg_bold(Role::Iris),
    );
    let mut x = 2;
    for word in l
        .tr(
            "theme|font|leader|scroll|clipboard|sleep|language",
            "тема|шрифт|клавиша входа|прокрутка|буфер обмена|сон|язык",
        )
        .split('|')
    {
        put(15, x, &format!(" {word} "), t.surface_band());
        x += word.chars().count() as u16 + 3;
    }
    put(
        17,
        2,
        l.tr(
            "Selecting a group opens its first page.",
            "Группа в дереве открывает свою первую страницу.",
        ),
        t.dim(),
    );
    put(
        r.height.saturating_sub(2),
        2,
        l.tr("Write layer: L1 (user)", "Слой записи: L1 (пользователь)"),
        t.role_fg(Role::Subtext),
    );
}
