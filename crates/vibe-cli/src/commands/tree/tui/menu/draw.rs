#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#f2-sort-menu");

use super::super::{
    render::{dialog, hint, localized},
    state::App,
    ui::{
        MsgDialog,
        system::modal::{MenuItem, Modal, ModalBlock, ModalKind},
    },
};
use super::MenuKind;
use ratatui_core::buffer::Buffer;
use ratatui_core::layout::Rect;
pub fn draw(area: Rect, buf: &mut Buffer, app: &App) {
    let Some(menu) = &app.menu else {
        return;
    };
    let l = app.lang;
    let title = localized(l, &menu.title);
    let MenuKind::Groups {
        groups,
        active_group,
        ..
    } = &menu.kind
    else {
        MsgDialog::new(title, l.tr("Coming soon", "Скоро будет доступно"))
            .render_local(area, buf, &app.theme, l);
        return;
    };
    let mut items = Vec::new();
    for (gi, g) in groups.iter().enumerate() {
        for (i, o) in g.options.iter().enumerate() {
            items.push(MenuItem {
                group: (i == 0 && groups.len() > 1).then(|| localized(l, &g.name)),
                label: localized(l, &o.label),
                key: if o.checked {
                    app.theme.glyphs().flag_on
                } else {
                    app.theme.glyphs().flag_off
                },
                danger: false,
                active: *active_group == gi && i == g.cursor,
            });
        }
    }
    let mut hints = vec![
        hint("Enter", l.tr("Select", "Выбрать"), 0),
        hint("Esc", l.tr("Cancel", "Отмена"), 1),
        hint("Up/Down", l.tr("Move", "Перейти"), 3),
    ];
    if groups.len() > 1 {
        hints.push(hint("Tab", l.tr("Group", "Группа"), 2));
    }
    let spec = dialog(
        ModalKind::Menu,
        title,
        vec![ModalBlock::MenuItems(items)],
        hints,
    );
    Modal::paint(area, &spec, &app.theme, buf);
}
