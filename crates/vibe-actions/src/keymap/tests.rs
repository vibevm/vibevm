#![allow(clippy::unwrap_used)]

use super::*;
use crate::{Action, ActionScope, InvokeOutcome, Registry, gate};

#[test]
fn key_and_string_serde_roundtrip() {
    use KeyCode::*;
    for code in [
        DoubleShift,
        Space,
        Enter,
        Tab,
        BackTab,
        Esc,
        Backspace,
        Delete,
        Insert,
        Home,
        End,
        PageUp,
        PageDown,
        Up,
        Down,
        Left,
        Right,
        F(0),
        F(3),
        F(255),
        Char('x'),
        Char('X'),
        Char(' '),
        Char('\n'),
        Char('я'),
        Char('+'),
        Char('-'),
        Char('^'),
        Char('?'),
        Char('/'),
    ] {
        for bits in 0..8 {
            let key = Key::new(code).with_mods(KeyModifiers(bits));
            let label = key.to_string();
            assert_eq!(Key::parse(&label), Ok(key));
            let json = serde_json::to_string(&key).unwrap();
            assert_eq!(json, serde_json::to_string(&label).unwrap());
            assert_eq!(serde_json::from_str::<Key>(&json).unwrap(), key);
        }
    }
}
#[test]
fn query_aliases_and_chords() {
    for raw in ["ctrl+k", "ctrl k", "ctrl-k", "^k", "C-k"] {
        assert_eq!(
            normalize_key_query(raw),
            Some(vec![Key::char('k').with_mods(KeyModifiers::CTRL)])
        );
    }
    assert_eq!(
        Key::parse("CTRL+SHIFT+K"),
        Ok(Key::char('K').with_mods(KeyModifiers::CTRL.with_shift()))
    );
    for (raw, label) in [
        ("shift shift", "DoubleShift"),
        ("double shift", "DoubleShift"),
        ("shift+f3", "Shift+F3"),
        ("shift f3", "Shift+F3"),
        ("shift+delete", "Shift+Delete"),
        ("alt+k", "Alt+K"),
        ("alt+backspace", "Alt+Backspace"),
        ("esc", "Esc"),
        ("?", "?"),
        ("ctrl+x q", "Ctrl+X q"),
        ("ctrl+x ctrl+q", "Ctrl+X Ctrl+Q"),
        ("shift-alt-ctrl-k", "Ctrl+Alt+Shift+K"),
    ] {
        let keys = normalize_key_query(raw).unwrap();
        assert_eq!(format_chord(&keys), label);
        assert_eq!(parse_chord(label).unwrap(), keys);
    }
    for raw in [
        "branch",
        "delete",
        "удалить",
        "commit",
        "",
        "ctrl+",
        "ctrl+ctrl+k",
        "F256",
    ] {
        assert_eq!(normalize_key_query(raw), None);
    }
    assert!(Key::parse("ctrl+x q").is_err());
}

#[test]
fn scoped_conflicts_and_labels() {
    let mut reg = Registry::new();
    let mut map = Keymap::new();
    let global = ActionScope::everywhere();
    let files = ActionScope::screen("files", global.label.clone());
    let other = ActionScope::screen("log", global.label.clone());
    let a = addr("action://files/open");
    let b = addr("action://files/list");
    let g = addr("action://core/open");
    for (id, scope) in [(&a, &files), (&b, &files), (&g, &global)] {
        reg.register(
            Action::builder(id.clone(), "Open", "Open item")
                .scope(scope.clone())
                .build(|_, _| Box::pin(async { Ok(InvokeOutcome::Done) }))
                .unwrap(),
        )
        .unwrap();
    }
    let chord = parse_chord("Ctrl+X q").unwrap();
    map.bind([Key::char('o')], a.clone(), ParamValues::new(), 0)
        .bind(chord.clone(), a.clone(), ParamValues::new(), 10);
    assert_eq!(map.bindings_for(&a).len(), 2);
    assert_eq!(map.primary_label(&a).as_deref(), Some("Ctrl+X q"));
    assert_eq!(map.primary_label(&b), None);
    assert!(map.conflicts_for(&reg, &other, &chord, None).is_empty());
    assert_eq!(
        map.conflicts_for(&reg, &files, &chord, None)[0].kind,
        ConflictKind::HardSameScope
    );
    map.bind(chord.clone(), g.clone(), ParamValues::new(), 100);
    assert!(gate::no_default_same_scope_conflicts(&reg, &map).is_empty());
    for (scope, id) in [(&global, &g), (&files, &a)] {
        let conflicts = map.conflicts_for(&reg, scope, &chord, Some(id));
        assert_eq!(conflicts.len(), 1);
        assert_eq!(
            conflicts[0].kind,
            ConflictKind::ShadowGlobalVsScreen { winner: g.clone() }
        );
    }
    map.bind(chord.clone(), b.clone(), ParamValues::new(), 100);
    assert_eq!(
        map.conflicts_for(&reg, &files, &chord, Some(&b))[1].kind,
        ConflictKind::ShadowGlobalVsScreen { winner: g }
    );
    assert_eq!(
        gate::no_default_same_scope_conflicts(&reg, &map),
        vec![ScopedConflict {
            chord,
            incumbent: a,
            scope_id: "files",
            kind: ConflictKind::HardSameScope
        }]
    );
}

fn addr(s: &str) -> ActionAddr {
    s.parse().unwrap()
}

fn always(_: &ActionAddr) -> bool {
    true
}

fn never(_: &ActionAddr) -> bool {
    false
}

#[test]
fn exact_single_key_match() {
    let mut km = Keymap::new();
    km.bind(
        [Key::new(KeyCode::Esc)],
        addr("action://vibe.tree/quit"),
        ParamValues::new(),
        0,
    );
    assert_eq!(
        km.resolve(&[Key::new(KeyCode::Esc)], always),
        Match::Found(addr("action://vibe.tree/quit"), ParamValues::new())
    );
}

#[test]
fn chord_prefix_needs_more() {
    let mut km = Keymap::new();
    km.bind(
        [Key::char('g'), Key::char('g')],
        addr("action://vibe.tree/top"),
        ParamValues::new(),
        0,
    );
    assert_eq!(km.resolve(&[Key::char('g')], always), Match::NeedMoreChords);
    assert_eq!(
        km.resolve(&[Key::char('g'), Key::char('g')], always),
        Match::Found(addr("action://vibe.tree/top"), ParamValues::new())
    );
}

#[test]
fn no_match_for_unknown() {
    let km = Keymap::new();
    assert_eq!(km.resolve(&[Key::char('z')], always), Match::NoMatch);
}

#[test]
fn disabled_binding_is_invisible_and_no_prefix() {
    let mut km = Keymap::new();
    // A two-key chord whose first key is unique to the disabled binding.
    km.bind(
        [Key::char('q'), Key::char('q')],
        addr("action://vibe.tree/quit"),
        ParamValues::new(),
        0,
    );
    // Everything disabled: 'q' alone is NoMatch (not NeedMoreChords).
    assert_eq!(km.resolve(&[Key::char('q')], never), Match::NoMatch);
    assert_eq!(
        km.resolve(&[Key::char('q'), Key::char('q')], never),
        Match::NoMatch
    );
}

#[test]
fn weight_breaks_an_exact_tie() {
    let mut km = Keymap::new();
    km.bind(
        [Key::new(KeyCode::F(1))],
        addr("action://vibe.tree/help"),
        ParamValues::new(),
        1,
    );
    km.bind(
        [Key::new(KeyCode::F(1))],
        addr("action://vibe.tree/search"),
        ParamValues::new(),
        5,
    );
    assert_eq!(
        km.resolve(&[Key::new(KeyCode::F(1))], always),
        Match::Found(addr("action://vibe.tree/search"), ParamValues::new())
    );
}

#[test]
fn conflicts_surfaced_for_same_chord() {
    let mut km = Keymap::new();
    km.bind(
        [Key::new(KeyCode::F(2))],
        addr("action://vibe.tree/a"),
        ParamValues::new(),
        0,
    );
    km.bind(
        [Key::new(KeyCode::F(2))],
        addr("action://vibe.tree/b"),
        ParamValues::new(),
        0,
    );
    let cs = km.conflicts(always);
    assert_eq!(cs.len(), 1);
    assert_eq!(cs[0].chord, vec![Key::new(KeyCode::F(2))]);
    assert_eq!(cs[0].bindings.len(), 2);
}

#[test]
fn empty_chord_binding_is_dropped() {
    let mut km = Keymap::new();
    km.bind([], addr("action://vibe.tree/x"), ParamValues::new(), 0);
    assert!(km.bindings().is_empty());
}

#[test]
fn modifiers_compose_and_test() {
    let m = KeyModifiers::NONE.with_shift().with_ctrl();
    assert!(m.contains(KeyModifiers::SHIFT));
    assert!(m.contains(KeyModifiers::CTRL));
    assert!(!m.contains(KeyModifiers::ALT));
    assert_eq!(
        m.with_alt().bits(),
        KeyModifiers::SHIFT.bits() | KeyModifiers::CTRL.bits() | KeyModifiers::ALT.bits()
    );
}

#[test]
fn shift_f6_roundtrips_through_key() {
    let k = Key::new(KeyCode::F(6)).with_mods(KeyModifiers::SHIFT);
    let again = Key {
        code: KeyCode::F(6),
        mods: KeyModifiers::SHIFT,
    };
    assert_eq!(k, again);
}
