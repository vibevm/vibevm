#![deny(unsafe_code)]
//! Wave 2A physical input, keyboard layout assistant, and settings witnesses.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::keyboard_layout::{EffectiveLayoutMap, LayoutAssistantState};
use super::physical_input::{
    PhysicalKeySource, parse_kitty_csi_u_physical_digit, resolve_shift_digit_layer1,
};

#[test]
fn p2a_step0_physical_and_layout_red() {
    let hint = parse_kitty_csi_u_physical_digit("\x1b[34:34:50;2u").expect("kitty base layout");
    assert_eq!(hint.source, PhysicalKeySource::KittyBaseLayout);
    assert_eq!(resolve_shift_digit_layer1(Some(hint)), Some(2));
    let map = EffectiveLayoutMap::from_ids(&["us".into(), "ru".into()], None);
    assert_eq!(map.resolve_shift_digit('№'), Some(3));
    let mut wizard = LayoutAssistantState::new();
    wizard.feed_char('"');
    wizard.feed_char('№');
    assert_eq!(wizard.detected_layout_id(), Some("ru"));
}

use super::keyboard_layout::BUILTIN_LAYOUTS;
use super::physical_input::{PROBE_CHORDS, TerminalKeyProbe, from_win32_vk};
use super::ui_prefs::*;
use crate::commands::tg_i18n::UiLang;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

#[test]
fn physical_input_shifted_rows() {
    for (layout, row) in [("us", "!@#$%^&*()"), ("ru", r#"!"№;%:?*()"#)] {
        let map = EffectiveLayoutMap::from_ids(&[layout.into()], None);
        for (c, d) in row.chars().zip([1, 2, 3, 4, 5, 6, 7, 8, 9, 0]) {
            assert_eq!(map.resolve_shift_digit(c), Some(d));
            for mods in [KeyModifiers::NONE, KeyModifiers::SHIFT] {
                let k = KeyEvent::new(KeyCode::Char(c), mods);
                assert_eq!(super::physical_input::shifted_digit(k), Some(d));
                let mut probe = TerminalKeyProbe::new();
                probe.record(k, None);
                if d == 6 {
                    assert!(probe.received("Shift+6"));
                }
            }
        }
    }
}
#[test]
fn kitty_digits_and_rejected_sequences() {
    for (symbol, digit) in [('!', 1), ('"', 2), ('№', 3), ('§', 3), ('£', 3)] {
        for prefix in ["\x1b[", ""] {
            let seq = format!(
                "{prefix}{}:{}:{};2u",
                symbol as u32,
                symbol as u32,
                48 + digit
            );
            let hint = parse_kitty_csi_u_physical_digit(&seq).unwrap();
            assert_eq!(resolve_shift_digit_layer1(Some(hint)), Some(digit));
        }
    }
    for seq in ["50;2u", "50:34:50;2:2u", "34::50;2u"] {
        assert_eq!(
            resolve_shift_digit_layer1(parse_kitty_csi_u_physical_digit(seq)),
            Some(2)
        );
    }
    for seq in [
        "",
        "50",
        "50u",
        "50;0u",
        "50;2:3u",
        "50;2:0u",
        "50;2:4u",
        "50;3u",
        "50;4u",
        "50;5u",
        "50;9u",
        "50;17u",
        "50;65u",
        "50;2:1:2u",
        "50;2;1u",
        "50:34:97;2u",
        "34;2u",
        "50:x:50;2u",
        "50:34:;2u",
        "50:34:50:51;2u",
        "50;xu",
        "+50;2u",
        "50; 2u",
        "1114112:34:50;2u",
        "999999999999999999999;2u",
        "50;2ux",
    ] {
        assert!(parse_kitty_csi_u_physical_digit(seq).is_none(), "{seq:?}");
    }
    assert_eq!(
        resolve_shift_digit_layer1(parse_kitty_csi_u_physical_digit("50;1u")),
        None
    );
}

#[test]
fn win32_recognizes_the_whole_shifted_row() {
    for d in 0..=9 {
        for shift in [false, true] {
            let hint = from_win32_vk(0x30 + d, shift, false).unwrap();
            assert_eq!(hint.base_digit, Some(d as u8));
            assert_eq!(hint.source, PhysicalKeySource::Win32VirtualKey);
            assert_eq!(
                resolve_shift_digit_layer1(Some(hint)),
                if shift { Some(d as u8) } else { None }
            );
        }
        assert!(from_win32_vk(0x30 + d, true, true).is_none());
    }
    for vk in [0, 0x2f, 0x3a, 0x60, u16::MAX] {
        assert!(from_win32_vk(vk, true, false).is_none());
    }
    assert_eq!(resolve_shift_digit_layer1(None), None);
}

#[test]
fn assistant_detects_each_preset_and_custom_assignment() {
    for layout in BUILTIN_LAYOUTS {
        let mut wizard = LayoutAssistantState::new();
        assert_eq!(wizard.detected_layout_id(), None);
        assert!(wizard.prompt_text(UiLang::En).contains('2'));
        wizard.feed_char(layout.shift_digits[1]);
        assert!(wizard.prompt_text(UiLang::Ru).contains('3'));
        wizard.feed_char(layout.shift_digits[2]);
        assert_eq!(wizard.detected_layout_id(), Some(layout.id));
        assert!(wizard.prompt_text(UiLang::En).contains('1'));
        wizard.feed_char(layout.shift_digits[0]);
        assert_eq!(wizard.detected_layout_id(), Some(layout.id));
        assert_eq!(wizard.custom_shift_digits(), None);
        assert_eq!(wizard.prompt_text(UiLang::Ru), "Раскладка готова");
        wizard.feed_char('x');
        assert_eq!(wizard.detected_layout_id(), Some(layout.id));
    }
    let mut wizard = LayoutAssistantState::new();
    wizard.feed_char('y');
    wizard.feed_char('z');
    assert_eq!(wizard.custom_shift_digits(), None);
    wizard.feed_char('x');
    assert_eq!(wizard.custom_shift_digits(), Some(['x', 'y', 'z']));
    assert_eq!(wizard.detected_layout_id(), None);
    let mut mismatch = LayoutAssistantState::new();
    for c in ['@', '#', '?'] {
        mismatch.feed_char(c);
    }
    assert_eq!(mismatch.detected_layout_id(), None);
    assert_eq!(mismatch.custom_shift_digits(), Some(['?', '@', '#']));
    let fr = BUILTIN_LAYOUTS
        .iter()
        .find(|l| l.id == "fr-azerty")
        .unwrap();
    assert_eq!(
        fr.unshifted_digit_chars,
        Some(['&', 'é', '"', '\'', '(', '-', 'è', '_', 'ç', 'à'])
    );
}

#[test]
fn multiple_layouts_custom_precedence_and_badges() {
    let map = EffectiveLayoutMap::from_ids(&["us".into(), "ru".into()], None);
    for (c, d) in [('!', 1), ('@', 2), ('"', 2), ('#', 3), ('№', 3)] {
        assert_eq!(map.resolve_shift_digit(c), Some(d));
    }
    for d in 1..=3 {
        assert_eq!(map.badge_for_subtab(d), format!("⇧{d}"));
    }
    for ids in [["us", "fr-azerty"], ["fr-azerty", "us"]] {
        let map = EffectiveLayoutMap::from_ids(&ids.map(String::from), None);
        for (c, d) in [('&', 1), ('é', 2), ('"', 3), ('@', 2)] {
            assert_eq!(map.resolve_shift_digit(c), Some(d));
        }
        assert_eq!(map.resolve_shift_digit('1'), None);
    }
    for (ids, expected) in [(["ru", "fr-azerty"], 2), (["fr-azerty", "ru"], 3)] {
        let map = EffectiveLayoutMap::from_ids(&ids.map(String::from), None);
        assert_eq!(map.resolve_shift_digit('"'), Some(expected));
    }
    let fr = EffectiveLayoutMap::from_ids(&["fr-azerty".into()], None);
    for (d, badge) in [(1, "&"), (2, "é"), (3, "\"")] {
        assert_eq!(fr.badge_for_subtab(d), badge);
    }
    let custom = EffectiveLayoutMap::from_ids(&["ru".into()], Some(['"', 'x', 'y']));
    assert_eq!(custom.resolve_shift_digit('"'), Some(1));
    assert_eq!(custom.resolve_shift_digit('№'), Some(3));
    assert_eq!(custom.badge_for_subtab(1), "\"");
    assert_eq!(custom.badge_for_subtab(0), "");
    assert_eq!(custom.badge_for_subtab(4), "");
    assert_eq!(
        EffectiveLayoutMap::from_ids(&[], None).resolve_shift_digit('@'),
        Some(2)
    );
}

#[test]
fn foreign_hint_is_suppressed_by_delivery_dismissal_or_mapping() {
    let map = EffectiveLayoutMap::from_ids(&["us".into()], None);
    for c in ['"', '№', '§', '£', '=', 'é'] {
        assert!(map.detect_foreign_shift_punctuation(c, false, false));
        assert!(!map.detect_foreign_shift_punctuation(c, true, false));
        assert!(!map.detect_foreign_shift_punctuation(c, false, true));
        let custom = EffectiveLayoutMap::from_ids(&[], Some([c, 'x', 'y']));
        assert!(!custom.detect_foreign_shift_punctuation(c, false, false));
    }
    for c in ['!', '@', '#', 'a', '0'] {
        assert!(!map.detect_foreign_shift_punctuation(c, false, false));
    }
}

#[test]
fn terminal_probe_records_all_chords_and_single_language_status() {
    let mut probe = TerminalKeyProbe::new();
    assert_eq!(probe.preferred_commit_submit_key(), "Ctrl+S");
    let assert_status = |probe: &TerminalKeyProbe, en: &str, ru: &str| {
        for (lang, expected, absent) in [(UiLang::En, en, ru), (UiLang::Ru, ru, en)] {
            let lines = probe.report_lines_for(lang);
            assert_eq!(
                lines.iter().filter(|s| s.contains(expected)).count(),
                PROBE_CHORDS.len()
            );
            assert!(!lines.iter().any(|s| s.contains(absent)));
            assert!(lines.last().unwrap().contains("F2/F9"));
        }
        assert_eq!(probe.report_lines(), probe.report_lines_for(UiLang::En));
    };
    assert_status(&probe, "not yet tested", "ещё не проверено");
    for d in 1..=3 {
        probe.record(
            KeyEvent::new(KeyCode::Char('?'), KeyModifiers::SHIFT),
            from_win32_vk(0x30 + d, true, false),
        );
    }
    for code in [KeyCode::F(3), KeyCode::F(6), KeyCode::F(8), KeyCode::Delete] {
        probe.record(KeyEvent::new(code, KeyModifiers::SHIFT), None);
    }
    for c in ['>', '<'] {
        probe.record(KeyEvent::new(KeyCode::Char(c), KeyModifiers::ALT), None);
    }
    probe.record(
        KeyEvent::new(KeyCode::Char('\\'), KeyModifiers::CONTROL),
        None,
    );
    for (code, mods) in [
        (KeyCode::Enter, KeyModifiers::CONTROL),
        (
            KeyCode::Char('K'),
            KeyModifiers::CONTROL | KeyModifiers::SHIFT,
        ),
        (KeyCode::F(7), KeyModifiers::SHIFT),
        (KeyCode::Up, KeyModifiers::ALT),
        (KeyCode::Down, KeyModifiers::ALT),
    ] {
        let mut rejected = TerminalKeyProbe::new();
        let mut release = KeyEvent::new(code, mods);
        release.kind = KeyEventKind::Release;
        rejected.record(release, None);
        assert!(PROBE_CHORDS.iter().all(|c| !rejected.received(c)));
        assert_eq!(rejected.preferred_commit_submit_key(), "Ctrl+S");
        probe.record(KeyEvent::new(code, mods), None);
    }
    assert_eq!(probe.observations.len(), 15);
    assert_eq!(PROBE_CHORDS.len(), 56);
    for (index, name) in [(53, "Alt+B"), (54, "Alt+Shift+R")] {
        assert_eq!(PROBE_CHORDS[index], name);
        let key = vibe_actions::Key::parse(name).unwrap();
        assert_eq!(super::physical_input::probe_index(key), Some(index));
    }
    assert_eq!(PROBE_CHORDS[52], "Alt+I");
    for chord in &PROBE_CHORDS[15..] {
        let (mods, key) = chord.rsplit_once('+').unwrap_or(("", *chord));
        let m = match mods {
            "" => KeyModifiers::NONE,
            "Alt" => KeyModifiers::ALT,
            "Ctrl" => KeyModifiers::CONTROL,
            "Shift" => KeyModifiers::SHIFT,
            "Alt+Shift" => KeyModifiers::ALT | KeyModifiers::SHIFT,
            _ => panic!("{chord}"),
        };
        let k = match key {
            "Enter" => KeyCode::Enter,
            "Up" => KeyCode::Up,
            "Down" => KeyCode::Down,
            "Left" => KeyCode::Left,
            "Right" => KeyCode::Right,
            "F5" => KeyCode::F(5),
            "F9" => KeyCode::F(9),
            "F11" => KeyCode::F(11),
            "PageUp" => KeyCode::PageUp,
            "PageDown" => KeyCode::PageDown,
            _ => KeyCode::Char(key.chars().next().unwrap().to_ascii_lowercase()),
        };
        probe.record(KeyEvent::new(k, m), None);
    }
    assert_eq!(probe.observations.len(), PROBE_CHORDS.len());
    assert_eq!(probe.preferred_commit_submit_key(), "Ctrl+Enter");
    for chord in PROBE_CHORDS {
        assert!(probe.received(chord), "{chord}");
    }
    assert_status(&probe, "received", "получено");
    let mut rejected = TerminalKeyProbe::new();
    let mut release = KeyEvent::new(KeyCode::F(8), KeyModifiers::SHIFT);
    release.kind = KeyEventKind::Release;
    rejected.record(release, None);
    rejected.record(KeyEvent::new(KeyCode::F(8), KeyModifiers::NONE), None);
    rejected.record(
        KeyEvent::new(KeyCode::Char('1'), KeyModifiers::CONTROL),
        from_win32_vk(0x31, true, false),
    );
    assert!(!rejected.received("Shift+F8"));
    assert!(!rejected.received("Shift+1"));
    assert_eq!(rejected.observations.len(), 3);
}

#[test]
fn preference_defaults_clamps_and_unicode_custom_bindings() {
    let schema = super::build_schema();
    let resolve = |text: &str| {
        vibe_settings::resolver::resolve(
            vibe_settings::loader::LayeredRaw {
                l1: text.parse().unwrap(),
                ..Default::default()
            },
            &schema,
            Default::default(),
            Default::default(),
        )
    };
    let defaults = resolve("");
    assert_eq!(read_ui_prefs(&defaults).1.tree_columns, 2);
    assert_eq!(
        read_keyboard_prefs(&defaults),
        KeyboardPrefs {
            layouts: vec!["us".into()],
            custom_shift_digits: None,
            hint_dismissed: false
        }
    );
    for key in [
        TREE_COLUMNS,
        KEYBOARD_LAYOUTS,
        KEYBOARD_CUSTOM_SHIFT_DIGITS,
        KEYBOARD_HINT_DISMISSED,
    ] {
        assert_eq!(
            schema.get(key).unwrap().scope,
            vibe_settings::schema::Scope::User
        );
    }
    for (value, expected) in [(-50, 1), (0, 1), (1, 1), (2, 2), (3, 3), (900, 3)] {
        assert_eq!(
            read_ui_prefs(&resolve(&format!(
                "[vibe.worktrees]\ntree_columns = {value}"
            )))
            .1
            .tree_columns,
            expected
        );
    }
    let custom = resolve(
        "[vibe.ui]\nkeyboard_layouts = 'us, ru,fr-azerty'\nkeyboard_custom_shift_digits = 'é№§'\nkeyboard_hint_dismissed = true",
    );
    assert_eq!(
        read_keyboard_prefs(&custom),
        KeyboardPrefs {
            layouts: vec!["us".into(), "ru".into(), "fr-azerty".into()],
            custom_shift_digits: Some(['é', '№', '§']),
            hint_dismissed: true
        }
    );
    for value in ["", "x", "abcd"] {
        assert_eq!(
            read_keyboard_prefs(&resolve(&format!(
                "[vibe.ui]\nkeyboard_custom_shift_digits = '{value}'"
            )))
            .custom_shift_digits,
            None
        );
    }
}
