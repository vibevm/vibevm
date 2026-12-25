#![deny(unsafe_code)]
//! Terminal delivery advice for a single proposed shortcut stroke.
use super::UiLang;
use crate::commands::tree::tui::settings::physical_input::{PROBE_CHORDS, TerminalKeyProbe};
use vibe_actions::{Key, KeyCode as K, KeyModifiers as M};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::commands::workspace_tui) enum TerminalDeliverability {
    Deliverable,
    Unreliable {
        reason_en: &'static str,
        reason_ru: &'static str,
        probe_chord: Option<&'static str>,
    },
}

impl TerminalDeliverability {
    pub(in crate::commands::workspace_tui) fn warning_line(self, lang: UiLang) -> &'static str {
        match self {
            Self::Deliverable => "",
            Self::Unreliable {
                reason_en,
                reason_ru,
                ..
            } => lang.tr(reason_en, reason_ru),
        }
    }

    pub(in crate::commands::workspace_tui) fn probe_hint(self, lang: UiLang) -> &'static str {
        match self {
            Self::Deliverable => "",
            Self::Unreliable {
                probe_chord: Some(_),
                ..
            } => lang.tr(
                "Try this shortcut in Terminal Key Probe.",
                "Проверьте сочетание в «Проверке клавиш терминала».",
            ),
            Self::Unreliable { .. } => {
                lang.tr("Choose another shortcut.", "Выберите другое сочетание.")
            }
        }
    }
}

// Match the checklist's event aliases without treating plain punctuation
// (e.g. a literal '!') as a request to bind a physical Shift+digit.
fn probe_name(key: Key) -> Option<&'static str> {
    crate::commands::tree::tui::settings::physical_input::probe_index(key).map(|i| PROBE_CHORDS[i])
}

pub(in crate::commands::workspace_tui) fn check_terminal_deliverability(
    key: Key,
    probe: Option<&TerminalKeyProbe>,
) -> TerminalDeliverability {
    use TerminalDeliverability::{Deliverable, Unreliable};
    if let Some(name) = probe_name(key) {
        if probe.is_some_and(|p| p.received(name)) {
            return Deliverable;
        }
        let (reason_en, reason_ru) = match name {
            "Ctrl+F11" | "Shift+F11" => (
                "Without modifiers F11 toggles full screen. Use F9 for bookmarks.",
                "Без модификатора F11 меняет режим экрана. Закладки — через F9.",
            ),
            "Alt+-" | "Alt+=" => (
                "Use F9: macOS types – or ≠ unless Option acts as Alt.",
                "Нажмите F9: без «Option как Alt» macOS вводит – или ≠.",
            ),
            _ => (
                "This terminal may not send this shortcut distinctly.",
                "Терминал может не различать это сочетание.",
            ),
        };
        return Unreliable {
            reason_en,
            reason_ru,
            probe_chord: Some(name),
        };
    }
    let (reason_en, reason_ru) = match (key.code, key.mods) {
        (K::Char('i' | 'I'), M::CTRL) => (
            "Ctrl+I may arrive as Tab.",
            "Вместо Ctrl+I может прийти Tab.",
        ),
        (K::Char('m' | 'M'), M::CTRL) => (
            "Ctrl+M may arrive as Enter.",
            "Вместо Ctrl+M может прийти Enter.",
        ),
        (K::Char('['), M::CTRL) => (
            "Ctrl+[ may arrive as Esc.",
            "Вместо Ctrl+[ может прийти Esc.",
        ),
        (K::Char(c), M::CTRL) if c.is_ascii_punctuation() => (
            "The terminal may not distinguish Ctrl with punctuation.",
            "Терминал может не различать Ctrl со знаком пунктуации.",
        ),
        (K::Char('h' | 'H'), M::CTRL) => (
            "Ctrl+H may arrive as Backspace.",
            "Вместо Ctrl+H может прийти Backspace.",
        ),
        (K::Char(_), m) if m == M::CTRL.with_shift() => (
            "The terminal may drop Shift when Ctrl is held.",
            "При нажатом Ctrl терминал может не передать Shift.",
        ),
        (K::Tab | K::Backspace | K::Space | K::Char(' '), M::CTRL) => (
            "The terminal may not send the modifier.",
            "Терминал может не передать клавишу-модификатор.",
        ),
        (K::DoubleShift, _) => (
            "Double Shift needs two quick Shift presses reported separately.",
            "Терминал должен передать два быстрых нажатия Shift по отдельности.",
        ),
        _ => return Deliverable,
    };
    Unreliable {
        reason_en,
        reason_ru,
        probe_chord: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TerminalDeliverability::{Deliverable, Unreliable};
    use ratatui_crossterm::crossterm::event::{KeyCode as Code, KeyEvent, KeyModifiers as Mods};

    fn stroke(name: &str) -> Key {
        vibe_actions::parse_chord(name).unwrap()[0]
    }

    fn assert_warning(result: TerminalDeliverability, expected: Option<&str>) {
        let Unreliable { probe_chord, .. } = result else {
            panic!("expected a warning")
        };
        assert_eq!(probe_chord, expected);
        assert_ne!(
            result.warning_line(UiLang::En),
            result.warning_line(UiLang::Ru)
        );
        for lang in [UiLang::En, UiLang::Ru] {
            for line in [result.warning_line(lang), result.probe_hint(lang)] {
                assert!((1..=68).contains(&line.chars().count()), "{line}");
                assert!(!line.contains("TerminalKeyProbe") && !line.contains("PROBE_CHORDS"));
            }
        }
    }

    #[test]
    fn punctuation_warning() {
        for c in [';', ',', '.', '\''] {
            assert_warning(
                check_terminal_deliverability(
                    Key {
                        code: K::Char(c),
                        mods: M::CTRL,
                    },
                    None,
                ),
                None,
            );
        }
    }
    #[test]
    fn ordinary_keys_need_no_probe() {
        for name in ["Ctrl+K", "Alt+Y", "F2", "Shift+F4", "q", "!"] {
            let result = check_terminal_deliverability(stroke(name), None);
            assert_eq!(result, Deliverable, "{name}");
            for lang in [UiLang::En, UiLang::Ru] {
                assert_eq!(result.warning_line(lang), "");
                assert_eq!(result.probe_hint(lang), "");
            }
        }
    }

    #[test]
    fn only_a_matching_observation_confirms_each_checklist_entry() {
        let events = [
            (Code::Char('!'), Mods::NONE),
            (Code::Char('2'), Mods::SHIFT),
            (Code::Char('#'), Mods::SHIFT),
            (Code::F(3), Mods::SHIFT),
            (Code::F(6), Mods::SHIFT),
            (Code::F(8), Mods::SHIFT),
            (Code::Delete, Mods::SHIFT),
            (Code::Char('>'), Mods::ALT | Mods::SHIFT),
            (Code::Char('<'), Mods::ALT),
            (Code::Char('\\'), Mods::CONTROL),
            (Code::Enter, Mods::CONTROL),
            (Code::Char('k'), Mods::CONTROL | Mods::SHIFT),
            (Code::F(7), Mods::SHIFT),
            (Code::Up, Mods::ALT),
            (Code::Down, Mods::ALT),
            (Code::Char('z'), Mods::ALT),
            (Code::Char('u'), Mods::ALT),
            (Code::Char('8'), Mods::ALT),
            (Code::Char('x'), Mods::ALT),
            (Code::Char('4'), Mods::ALT),
            (Code::Char('5'), Mods::ALT),
            (Code::Char('6'), Mods::ALT),
            (Code::Char(','), Mods::ALT),
            (Code::Char('.'), Mods::ALT),
            (Code::Char('['), Mods::ALT),
            (Code::Char(']'), Mods::ALT),
            (Code::Char('-'), Mods::CONTROL),
            (Code::Char('='), Mods::CONTROL),
            (Code::Char('l'), Mods::CONTROL),
            (Code::F(5), Mods::SHIFT),
            (Code::F(9), Mods::SHIFT),
            (Code::Enter, Mods::SHIFT),
            (Code::Up, Mods::ALT | Mods::SHIFT),
            (Code::Down, Mods::ALT | Mods::SHIFT),
            (Code::Left, Mods::ALT | Mods::SHIFT),
            (Code::Right, Mods::ALT | Mods::SHIFT),
            (Code::Char('f'), Mods::ALT),
            (Code::Char('h'), Mods::ALT),
            (Code::Char('n'), Mods::ALT),
            (Code::Char('l'), Mods::ALT),
            (Code::Char('w'), Mods::ALT),
            (Code::Char('j'), Mods::ALT),
            (Code::Char('k'), Mods::ALT),
            (Code::Char('r'), Mods::ALT),
            (Code::F(5), Mods::NONE),
            (Code::PageDown, Mods::ALT),
            (Code::PageUp, Mods::ALT),
            (Code::Char('m'), Mods::ALT),
            (Code::F(11), Mods::CONTROL),
            (Code::F(11), Mods::SHIFT),
            (Code::Char('-'), Mods::ALT),
            (Code::Char('='), Mods::ALT),
            (Code::Char('i'), Mods::ALT),
            (Code::Char('b'), Mods::ALT),
            (Code::Char('r'), Mods::ALT | Mods::SHIFT),
            (Code::Char('^'), Mods::SHIFT),
        ];
        assert_eq!(events.len(), PROBE_CHORDS.len());
        for (name, (code, mods)) in PROBE_CHORDS.into_iter().zip(events) {
            let mut probe = TerminalKeyProbe::new();
            let key = stroke(name);
            let warning = check_terminal_deliverability(key, None);
            assert_warning(warning, Some(name));
            probe.record(KeyEvent::new(code, mods), None);
            assert_eq!(
                check_terminal_deliverability(key, Some(&probe)),
                Deliverable,
                "{name}"
            );
            for other in PROBE_CHORDS.into_iter().filter(|other| *other != name) {
                assert_warning(
                    check_terminal_deliverability(stroke(other), Some(&probe)),
                    Some(other),
                );
            }
        }
    }

    #[test]
    fn lost_modifiers_and_option_symbols_do_not_confirm_shortcuts() {
        let mut probe = TerminalKeyProbe::new();
        for code in [Code::F(11), Code::Char('–'), Code::Char('≠')] {
            probe.record(KeyEvent::new(code, Mods::NONE), None);
        }
        for name in ["Ctrl+F11", "Shift+F11", "Alt+-", "Alt+="] {
            let result = check_terminal_deliverability(stroke(name), Some(&probe));
            assert_warning(result, Some(name));
            for lang in [UiLang::En, UiLang::Ru] {
                assert!(result.warning_line(lang).contains("F9"));
            }
        }
    }

    #[test]
    fn legacy_aliases_and_timing_sensitive_keys_warn_in_both_languages() {
        for (name, alias) in [("Ctrl+I", "Tab"), ("Ctrl+M", "Enter"), ("Ctrl+[", "Esc")] {
            let result = check_terminal_deliverability(stroke(name), None);
            assert_warning(result, None);
            for lang in [UiLang::En, UiLang::Ru] {
                assert!(result.warning_line(lang).contains(alias));
            }
        }
        for name in [
            "Ctrl+Shift+Z",
            "Ctrl+Tab",
            "Ctrl+Backspace",
            "Ctrl+Space",
            "DoubleShift",
        ] {
            assert_warning(check_terminal_deliverability(stroke(name), None), None);
        }
    }
}
