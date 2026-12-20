#![deny(unsafe_code)]
use super::super::log::live_keys::LiveKeys;
use super::*;
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};
use vibe_actions::Keymap;
const GROUP: &str = "vibe.commit";
const RESOLVER: &str = "vibe.commit.resolver";
const SHELF: &str = "vibe.commit.shelf";
impl CommitScreenState {
    pub(in crate::commands::workspace_tui) fn set_keymap(
        &mut self,
        defaults: &Keymap,
        effective: &Keymap,
    ) {
        self.keys = LiveKeys::new(GROUP, defaults, effective);
    }
    pub(super) fn shortcut(&self, name: &str, fallback: &str) -> String {
        self.keys.label(GROUP, name, fallback)
    }
    pub(super) fn translate(&self, k: KeyEvent) -> Option<KeyEvent> {
        let literal = matches!(k.code, K::Char(_)) && !k.modifiers.intersects(M::ALT | M::CONTROL);
        if let Some(Overlay::ConflictResolver(r)) = &self.overlay {
            if r.editor.is_some() && literal {
                return Some(k);
            }
            return self.keys.event(k, |a| {
                a.group() == RESOLVER
                    && (r.editor.is_none() || matches!(a.name(), "finish" | "cancel"))
            });
        }
        if self.overlay.is_some() {
            return self
                .keys
                .event(k, |a| a.group() == GROUP && a.name() == "amend");
        }
        let message = self.focus == CommitFocus::Message;
        if message
            && (literal
                || k.modifiers == M::CONTROL | M::SHIFT && matches!(k.code, K::Char('k' | 'K')))
        {
            return Some(k);
        }
        let diff = self.focus == CommitFocus::Diff;
        let tree = self.focus == CommitFocus::Tree;
        let category = if tree {
            self.rows().get(self.cursor).map(|r| r.category)
        } else {
            None
        };
        let shelf = matches!(category, Some(6 | 10));
        let fold = matches!(category, Some(5 | 9));
        let staging = self.staging();
        self.keys.event(k, |a| match a.group() {
            RESOLVER => false,
            SHELF => {
                if a.name() == "fold" {
                    fold
                } else {
                    shelf
                }
            }
            "vibe.commit.diff" | "vibe.diff" => {
                diff && self.preview.is_none()
                    && match a.name() {
                        "stage" => staging,
                        "mark" => !staging,
                        _ => true,
                    }
            }
            GROUP => match a.name() {
                "commit" | "history" | "menu" | "back" | "message" | "next" | "prev" | "amend"
                | "refresh" => true,
                "push" | "shelve" | "rollback" | "undo" => !message,
                "file.next" | "file.prev" => diff || tree,
                "secrets" => diff,
                "stage" => tree && !fold && staging,
                "mark" => tree && !fold && !staging,
                "stage.all" | "unstage.all" => tree && staging,
                "all" | "clear" => tree && !staging,
                "move" => !staging && (tree || diff && self.preview.is_none()),
                "mode.switch" => true,
                "resolve" => tree && !shelf,
                _ => tree,
            },
            _ => false,
        })
    }
    pub(super) fn menu_label(&self, i: usize, label: &str) -> String {
        let key = match i {
            0 => self.shortcut("list", "F7"),
            4 => self.shortcut("move", "F6"),
            7 => self.shortcut("refresh", "Ctrl+R"),
            10 => self.shortcut("shelve", "Alt+S"),
            11 | 14 => self.keys.label(SHELF, "apply", "Enter"),
            13 | 16 => self.keys.label(SHELF, "delete", "Del"),
            _ => return label.into(),
        };
        format!("{label}  {key}")
    }
    pub(super) fn diff_hint(&self, l: UiLang) -> String {
        let localized = |key: String| {
            if key == "Space" {
                l.tr("Space", "Пробел").to_owned()
            } else {
                key
            }
        };
        let zoom = if self.zoom {
            l.tr("normal view", "обычный вид")
        } else {
            l.tr("full screen", "во весь экран")
        };
        if self.staging() {
            let stage = localized(self.keys.label("vibe.commit.diff", "stage", "Space"));
            let f = self.keys.label("vibe.commit.diff", "zoom", "f");
            return format!(
                "{stage}: {} · s: {} · {f}: {zoom} · Esc: {}",
                l.tr("stage/unstage", "в индекс/из индекса"),
                l.tr("lines", "строки"),
                l.tr("back", "назад")
            );
        }
        [
            ("vibe.commit.diff", "zoom", "f", zoom),
            (
                "vibe.diff",
                "revert.hunk",
                "u",
                l.tr("revert hunk", "откатить кусок"),
            ),
            (
                "vibe.diff",
                "revert.file",
                "F8",
                l.tr("⚠ revert file", "⚠ откатить файл"),
            ),
            (
                "vibe.diff",
                "revert.lines",
                "Shift+U",
                l.tr("revert lines", "откатить строки"),
            ),
            ("vibe.commit.diff", "mark", "Space", l.tr("select", "выбор")),
            ("vibe.diff", "mode.toggle", "v", l.tr("view", "вид")),
        ]
        .into_iter()
        .filter_map(|(group, id, key, label)| {
            let key = localized(self.keys.label(group, id, key));
            (key != "—").then(|| format!("{key}: {label}"))
        })
        .collect::<Vec<_>>()
        .join(" · ")
    }
    pub(super) fn live_hint(&self, hint: String, category: Option<u8>) -> String {
        if self.overlay.is_some() {
            return hint;
        }
        let shelf = matches!(category, Some(6 | 10));
        // Substitute each original token once, so swapping two keys never remaps the result.
        hint.split_inclusive([' ', '·'])
            .map(|word| {
                let token = word.trim_end_matches([' ', ':', ',']);
                let key = match token {
                    "Ctrl+S/Ctrl+Enter" => self.keys.labels(GROUP, "commit", token),
                    "Ctrl+Shift+K" => self.shortcut("push", token),
                    "Ctrl+Z" if self.focus != CommitFocus::Message => self.shortcut("undo", token),
                    "F8" => self.shortcut("rollback", token),
                    "Space" | "Пробел" => {
                        self.shortcut(if self.staging() { "stage" } else { "mark" }, token)
                    }
                    "Alt+I" => self.shortcut("mode.switch", token),
                    "Ctrl+K" => self.shortcut("message", token),
                    "g" => self.shortcut("group", token),
                    "F2" => self.shortcut("menu", token),
                    "F4" => self.shortcut("files", token),
                    "Tab" => self.shortcut("next", token),
                    "Esc" => self.shortcut("back", token),
                    "Enter" if shelf => self.keys.label(SHELF, "apply", token),
                    "Enter" => self.shortcut("resolve", token),
                    "Del" => self.keys.label(SHELF, "delete", token),
                    _ => return word.to_owned(),
                };
                key + &word[token.len()..]
            })
            .collect()
    }
    pub(super) fn resolver_hint(&self, hint: &str) -> String {
        hint.split_inclusive([' ', '/'])
            .map(|word| {
                let token = word.trim_end_matches([' ', ':', '/']);
                let name = match token {
                    "n" => "next",
                    "p" => "prev",
                    "a" => "ours",
                    "b" => "theirs",
                    "3" => "both",
                    "A" => "auto",
                    "e" => "edit",
                    "s" | "Tab" => "switch",
                    "Ctrl+S" => "save",
                    "Esc" => "cancel",
                    "←" => "left",
                    "→" => "right",
                    _ => return word.to_owned(),
                };
                self.keys.label(RESOLVER, name, token) + &word[token.len()..]
            })
            .collect()
    }
}
#[test]
fn live_rebind_commit_primary_and_secondary() {
    use super::super::actions_catalog::WorkspaceActionBundle;
    use super::tests::{key, render};
    use vibe_actions::{ActionAddr, Key, KeymapOverlay};

    let bundle = WorkspaceActionBundle::build();
    let (defaults, registry) = (&bundle.keymap, &bundle.registry);
    let addr = ActionAddr::new(GROUP, "commit").unwrap();
    let mut overlay = KeymapOverlay::default();
    // F7 belongs to Create changelist in the default map.
    overlay
        .replace_primary(defaults, registry, &addr, Key::parse("F7").unwrap(), true)
        .unwrap();
    for (secondary, labels) in [(true, "F7/Ctrl+Enter"), (false, "F7")] {
        if !secondary {
            overlay
                .remove_binding(
                    defaults,
                    registry,
                    &addr,
                    &[Key::parse("Ctrl+Enter").unwrap()],
                )
                .unwrap();
        }
        let mut state = CommitScreenState::default();
        state.set_keymap(defaults, &overlay.apply(defaults, registry));
        state.focus_message();
        for (w, h) in [(80, 24), (120, 36)] {
            for (lang, action) in [(UiLang::En, "Commit"), (UiLang::Ru, "Коммит")] {
                let frame = render(&state, lang, w, h, "Ctrl+S");
                assert!(
                    frame.contains(&format!("{labels}: {}", lang.tr("Commit", "коммит"))),
                    "{frame}"
                );
                assert!(frame.contains(&format!("[ {action} (F7) ]")), "{frame}");
                assert_eq!(frame.contains("Ctrl+Enter"), secondary, "{frame}");
            }
        }
        // An empty selection makes submit observable without writing a commit.
        for (code, mods, submits) in [
            (K::F(7), M::NONE, true),
            (K::Enter, M::CONTROL, secondary),
            (K::Char('s'), M::CONTROL, false),
        ] {
            state.notice = None;
            key(&mut state, code, mods);
            assert_eq!(
                state.notice.as_deref(),
                submits.then_some("Select files to commit"),
                "{labels}: {code:?}"
            );
        }
    }
}

#[test]
fn live_rebind_commit_menu() {
    let mut s = CommitScreenState::default();
    let (d, e) = super::super::log::live_keys::rebound(GROUP, "menu");
    s.set_keymap(&d, &e);
    let key = |i| ratatui_crossterm::crossterm::event::Event::Key(KeyEvent::new(K::F(i), M::NONE));
    s.handle(&key(2), false, UiLang::En);
    assert!(s.overlay.is_none());
    assert_eq!(s.live_hint("F2: menu".into(), None), "F12: menu");
    s.handle(&key(12), false, UiLang::En);
    assert!(matches!(s.overlay, Some(Overlay::Menu(_))));
}
