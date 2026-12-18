#![deny(unsafe_code)]
use super::*;
use vibe_actions::Keymap;
const GROUP: &str = "vibe.worktrees";
impl Worktrees {
    pub(in crate::commands::workspace_tui) fn set_keymap(
        &mut self,
        defaults: &Keymap,
        effective: &Keymap,
    ) {
        self.keys = super::super::log::live_keys::LiveKeys::new(GROUP, defaults, effective);
    }
    pub(super) fn shortcut(&self, name: &str, fallback: &str) -> String {
        self.keys.label(GROUP, name, fallback)
    }
}
#[test]
fn live_rebind_remove() {
    let mut a = super::tests_views::app(1, false);
    let (d, e) = super::super::log::live_keys::rebound(GROUP, "remove");
    a.worktrees.set_keymap(&d, &e);
    let bar = actions::format_keybar(false, UiLang::En, false, &a.worktrees);
    assert!(bar.contains("F12: Remove") && !bar.contains("F8:"));
    let key = |i| KeyEvent::new(K::F(i), KeyModifiers::NONE);
    assert_eq!(a.worktrees.keys.event(key(8), |_| true), None);
    assert_eq!(a.worktrees.keys.event(key(12), |_| true), Some(key(8)));
}
