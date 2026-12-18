#![deny(unsafe_code)]
use super::super::{actions_catalog::WorkspaceActionBundle, shortcuts_view};
use super::*;
use crate::commands::tree::tui::keymap_bridge;
use ratatui_crossterm::crossterm::event::{Event, KeyCode as K, KeyEvent, KeyModifiers as M};
use std::sync::LazyLock;
use vibe_actions::{ActionAddr, KeyCode, KeyModifiers, Keymap, Match};

const GROUP: &str = "vibe.files";
static DEFAULTS: LazyLock<Keymap> =
    LazyLock::new(|| project(&WorkspaceActionBundle::build().keymap));

fn project(map: &Keymap) -> Keymap {
    let mut result = Keymap::new();
    for b in map.bindings().iter().filter(|b| {
        b.addr.group() == GROUP
            || (b.addr.group() == "core" && matches!(b.addr.name(), "search" | "quit"))
    }) {
        result.bind(b.chord.clone(), b.addr.clone(), b.params.clone(), b.weight);
    }
    result
}

impl FileManagerWidget {
    #[allow(dead_code)]
    pub(in crate::commands::workspace_tui) fn set_keymap(
        &mut self,
        defaults: &Keymap,
        effective: &Keymap,
    ) {
        self.keymaps = Some((project(defaults), project(effective)));
    }

    pub(super) fn shortcut(&self, id: &str) -> String {
        let map = self.keymaps.as_ref().map_or(&*DEFAULTS, |(_, map)| map);
        let group = if matches!(id, "search" | "quit") {
            "core"
        } else {
            GROUP
        };
        let addr = ActionAddr::new(group, id).expect("Files keybar action");
        if id == "quit"
            && map.bindings_for(&addr).iter().any(|b| {
                b.chord.len() == 1
                    && b.chord[0].code == KeyCode::F(10)
                    && b.chord[0].mods == KeyModifiers::NONE
            })
        {
            return "F10".into();
        }
        map.primary_label(&addr).unwrap_or_else(|| "—".into())
    }

    // Only physical input passes this boundary. Menu and mouse targets already
    // encode an action as its canonical event, not a physical shortcut.
    pub(super) fn mapped_key(&self, k: KeyEvent) -> Option<KeyEvent> {
        let Some((defaults, effective)) = &self.keymaps else {
            return Some(k);
        };
        if k.modifiers.intersects(M::SUPER | M::META | M::HYPER)
            || (k.modifiers == M::CONTROL && k.code == K::Char('x'))
        {
            return Some(k);
        }
        let Some(mut key) = keymap_bridge::event_to_key(&Event::Key(k)) else {
            return Some(k);
        };
        if let KeyCode::Char(c) = key.code {
            // Shift is implicit in these printed symbols on some terminals.
            if matches!(c, '?' | '<' | '>' | '+' | '*' | '~' | ':')
                && k.modifiers.contains(M::SHIFT)
                && !k.modifiers.contains(M::CONTROL)
            {
                key.mods = if k.modifiers.contains(M::ALT) {
                    KeyModifiers::ALT
                } else {
                    KeyModifiers::NONE
                };
            }
            if key.mods.contains(KeyModifiers::SHIFT) {
                key.code = KeyCode::Char(c.to_ascii_uppercase());
            } else if key.mods != KeyModifiers::NONE {
                key.code = KeyCode::Char(c.to_ascii_lowercase());
            }
        }
        // The command line only owns the append shortcut; other keys are field input.
        // Core labels belong on the bar, but the shell dispatches their keys.
        let enabled = |addr: &ActionAddr| {
            addr.group() == GROUP && (!self.cmdline_active || addr.name() == "append")
        };
        let old = defaults.resolve(&[key], enabled);
        let new = effective.resolve(&[key], enabled);
        if old == new {
            return Some(k);
        }
        let Match::Found(addr, _) = new else {
            return None;
        };
        let binding = defaults.bindings_for(&addr).first().copied()?;
        let Event::Key(mapped) = shortcuts_view::event(binding.chord[0])? else {
            return None;
        };
        Some(mapped)
    }
}

#[cfg(test)]
#[test]
fn mkdir_rebind_updates_bar_menu_and_input_without_remapping_menu_commands() {
    use crate::commands::tree::tui::settings::{TreeSettings, ui_prefs::read_ui_prefs};
    use ratatui_core::{buffer::Buffer, layout::Rect};
    let mut w = FileManagerWidget::new(FileManagerMode::SinglePane, PathBuf::from("."), None);
    let mut map = Keymap::new();
    for b in DEFAULTS.bindings() {
        let chord = if b.addr.name() == "mkdir" {
            vibe_actions::parse_chord("Alt+M").unwrap()
        } else {
            b.chord.clone()
        };
        map.bind(chord, b.addr.clone(), b.params.clone(), b.weight);
    }
    w.set_keymap(&DEFAULTS, &map);
    let settings = TreeSettings::new();
    let prefs = settings.load();
    let theme = settings.theme(&prefs);
    let policy = read_ui_prefs(&prefs).1.into();
    let draw = |w: &mut FileManagerWidget| {
        let area = Rect::new(0, 0, 140, 20);
        let mut buf = Buffer::empty(area);
        w.draw(
            area,
            &mut buf,
            &theme,
            &policy,
            &DirMetaCache::default(),
            UiLang::En,
        );
        buf.content.iter().map(|c| c.symbol()).collect::<String>()
    };
    let press = |w: &mut FileManagerWidget, code, mods| {
        w.handle(
            &Event::Key(KeyEvent::new(code, mods)),
            &mut DirMetaCache::default(),
        );
    };
    let bar = draw(&mut w);
    assert!(bar.contains("Alt+MMkdir") && !bar.contains("F7"));
    press(&mut w, K::F(7), M::NONE);
    assert!(!w.captures());
    press(&mut w, K::Char('m'), M::ALT);
    assert!(matches!(w.modal, Modal::Mkdir(_)));
    press(&mut w, K::Esc, M::NONE);
    w.modal = Modal::Menu(1, 4, vec![]);
    let menu = draw(&mut w);
    assert!(menu.contains("Mkdir  Alt+M") && !menu.contains("F7"));
    press(&mut w, K::Enter, M::NONE);
    assert!(matches!(w.modal, Modal::Mkdir(_)));
}
