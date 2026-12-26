#![deny(unsafe_code)]
use super::super::WorkspaceApp;
use vibe_actions::ActionAddr;
pub(in crate::commands::workspace_tui) fn sync_all_screen_keymaps(app: &mut WorkspaceApp) {
    app.user_keymap.bind_root(&app.root, &app.actions);
    if let Some(settings) = &mut app.settings {
        settings.focus_key = live_label(
            &app.user_keymap,
            &app.actions.keymap,
            "vibe.prefs",
            "focus",
            "Tab",
        );
    }
    let d = &app.actions.keymap;
    let e = app.user_keymap.effective_keymap();
    app.files.set_keymap(d, e);
    app.embedded_files.set_keymap(d, e);
    app.worktrees.set_keymap(d, e);
    app.commit.set_keymap(d, e);
    app.log.set_keymap(d, e);
    app.branches.set_keymap(d, e);
    app.repos.set_keymap(d, e);
    app.tg.set_keymap(d, e);
    app.contrib.set_keymap(d, e);
}
pub(in crate::commands::workspace_tui) fn live_label(
    user: &super::user_keymap::UserKeymapState,
    defaults: &vibe_actions::Keymap,
    group: &str,
    name: &str,
    default: &str,
) -> String {
    let addr = ActionAddr::new(group, name).unwrap();
    if user.is_modified(&addr, defaults) {
        user.effective_keymap()
            .primary_label(&addr)
            .unwrap_or_else(|| "—".into())
    } else {
        default.into()
    }
}
