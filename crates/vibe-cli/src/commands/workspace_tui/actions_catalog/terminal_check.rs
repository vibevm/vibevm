//! Terminal delivery advice for a single proposed shortcut stroke.
#![deny(unsafe_code)]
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
    let index = match (key.code, key.mods) {
        (K::Char('1' | '!'), M::SHIFT) => 0,
        (K::Char('2' | '@'), M::SHIFT) => 1,
        (K::Char('3' | '#'), M::SHIFT) => 2,
        (K::F(3), M::SHIFT) => 3,
        (K::F(6), M::SHIFT) => 4,
        (K::F(8), M::SHIFT) => 5,
        (K::Delete, M::SHIFT) => 6,
        (K::Char('>'), m) if m == M::ALT || m == M::ALT.with_shift() => 7,
        (K::Char('<'), m) if m == M::ALT || m == M::ALT.with_shift() => 8,
        (K::Char('\\'), M::CTRL) => 9,
        (K::Enter, M::CTRL) => 10,
        (K::Char('k' | 'K'), m) if m == M::CTRL.with_shift() => 11,
        (K::F(7), M::SHIFT) => 12,
        (K::Up, M::ALT) => 13,
        (K::Down, M::ALT) => 14,
        _ => return None,
    };
    Some(PROBE_CHORDS[index])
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
        return Unreliable {
            reason_en: "This terminal may not send this shortcut distinctly.",
            reason_ru: "Терминал может не различать это сочетание.",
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
        (K::Char('h' | 'H'), M::CTRL) => (
            "Ctrl+H may arrive as Backspace.",
            "Вместо Ctrl+H может прийти Backspace.",
        ),
        (K::Char(_), m) if m == M::CTRL.with_shift() => (
            "The terminal may drop Shift when Ctrl is held.",
            "При нажатом Ctrl терминал может не передать Shift.",
        ),
        (K::Enter, M::SHIFT) | (K::Tab | K::Backspace | K::Space | K::Char(' '), M::CTRL) => (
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
    fn ordinary_keys_need_no_probe() {
        for name in ["Ctrl+K", "Alt+W", "F2", "F5", "Shift+F5", "q", "!"] {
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
            "Shift+Enter",
            "Ctrl+Tab",
            "Ctrl+Backspace",
            "Ctrl+Space",
            "DoubleShift",
        ] {
            assert_warning(check_terminal_deliverability(stroke(name), None), None);
        }
    }
}
