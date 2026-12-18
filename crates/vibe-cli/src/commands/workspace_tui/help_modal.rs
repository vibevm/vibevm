#![deny(unsafe_code)]
use super::{
    shortcuts_view::{ShortcutsHost, ShortcutsView},
    *,
};
#[derive(Default)]
pub(super) struct Help {
    pub open: bool,
    pub(super) modal: ShortcutsView,
    pub(super) page: ShortcutsView,
}
pub(super) fn open(app: &mut WorkspaceApp) {
    open_with_query(app, "");
}
pub(super) fn open_with_query(app: &mut WorkspaceApp, query: &str) {
    app.help.open = true;
    app.help.modal = ShortcutsView::new(app, ShortcutsHost::HelpModal);
    if !query.is_empty() {
        app.help.modal.set_query(query);
    }
}
pub(super) fn draw(area: Rect, buf: &mut Buffer, app: &mut WorkspaceApp) {
    if !app.help.modal.ready() {
        open(app);
    }
    app.help.modal.draw(area, buf, &app.theme, app.lang);
}
#[cfg(test)]
impl Help {
    // Standalone rendering without a running shell.
    pub fn draw(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        screen: Screen,
        _hits: &mut crate::commands::tree::tui::ui::hit_map::HitMap,
    ) {
        if self.open {
            ShortcutsView::build(
                &actions_catalog::WorkspaceActionBundle::build(),
                &vibe_actions::Ctx::new(),
                screen,
                lang,
                ShortcutsHost::HelpModal,
            )
            .draw(area, buf, theme, lang);
        }
    }
}
#[cfg(test)]
#[path = "z1_z2_t0_tests.rs"]
mod z1_z2_t0_tests;
