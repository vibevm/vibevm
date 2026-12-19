#![deny(unsafe_code)]
use super::*;
use crate::{
    Action, ActionScope, BUILTIN_DEFAULT_WEIGHT, BindingPolicy, BindingPolicy::*, InvokeOutcome,
    MessageKey, Msg, Registry,
};
use BindingValidationError as Error;
use std::collections::BTreeMap;

fn key(s: &str) -> Key {
    Key::parse(s).unwrap()
}
fn screen(id: &'static str) -> ActionScope {
    ActionScope::screen(id, Msg::new(MessageKey::new(id), id))
}
fn text() -> ActionScope {
    ActionScope::text_input("editor", Msg::new(MessageKey::new("editor"), "Editor"))
}
fn register(
    reg: &mut Registry,
    name: &str,
    scope: ActionScope,
    policy: BindingPolicy,
) -> ActionAddr {
    let addr = ActionAddr::parse(&format!("action://files/{name}")).unwrap();
    reg.register(
        Action::builder(addr.clone(), "Open", "Open item")
            .scope(scope)
            .policy(policy)
            .build(|_, _| Box::pin(async { Ok(InvokeOutcome::Done) }))
            .unwrap(),
    )
    .unwrap();
    addr
}
fn entry(line: usize, keys: &[&str]) -> RawBindingEntry {
    RawBindingEntry {
        line,
        keys: keys.iter().map(|s| s.to_string()).collect(),
    }
}

#[test]
fn apply_replaces_weighted_primary_and_prunes_restored_defaults() {
    let mut reg = Registry::new();
    let a = register(&mut reg, "open", screen("files"), Rebindable);
    let b = register(&mut reg, "save", screen("files"), Rebindable);
    let mut defaults = Keymap::new();
    defaults
        .bind([key("F1")], a.clone(), ParamValues::new(), 1)
        .bind([key("F2")], a.clone(), ParamValues::new(), 23)
        .bind([key("F3")], b.clone(), ParamValues::new(), 7);
    let mut overlay = KeymapOverlay::default();
    assert!(overlay.is_empty());
    overlay
        .replace_primary(&defaults, &reg, &a, key("F4"), false)
        .unwrap();
    assert!(overlay.is_modified(&a, &defaults));
    let effective = overlay.apply(&defaults, &reg);
    assert_eq!(effective.primary_label(&a).unwrap(), "F4");
    assert_eq!(effective.bindings_for(&a)[0].weight, 23);
    assert_eq!(effective.bindings_for(&a)[1].weight, 1);
    assert_eq!(effective.resolve(&[key("F2")], |_| true), Match::NoMatch);
    assert_eq!(
        effective.resolve(&[key("F4")], |_| true),
        Match::Found(a.clone(), ParamValues::new())
    );
    assert_eq!(effective.primary_label(&b).unwrap(), "F3");
    overlay
        .replace_primary(&defaults, &reg, &a, key("F2"), false)
        .unwrap();
    assert!(overlay.is_empty());
    overlay.unbind_all(&defaults, &reg, &b).unwrap();
    assert!(overlay.get(&b).unwrap().is_empty());
    assert!(overlay.apply(&defaults, &reg).bindings_for(&b).is_empty());
    assert_eq!(
        overlay
            .apply(&defaults, &Registry::new())
            .bindings_for(&b)
            .len(),
        1
    );
    overlay.reset_one(&b);
    assert!(!overlay.is_modified(&b, &defaults));
}

#[test]
fn no_default_secondary_round_trip_and_reset() {
    let mut reg = Registry::new();
    let a = register(&mut reg, "new", screen("files"), Rebindable);
    let defaults = Keymap::new();
    let mut overlay = KeymapOverlay::default();
    for k in ["Ctrl+K", "F2", "F2"] {
        overlay
            .add_secondary(&defaults, &reg, &a, key(k), false)
            .unwrap();
    }
    assert_eq!(overlay.len(), 1);
    assert_eq!(overlay.to_raw_bindings()[&a.to_string()], ["Ctrl+K", "F2"]);
    assert_eq!(
        overlay.apply(&defaults, &reg).bindings_for(&a)[0].weight,
        BUILTIN_DEFAULT_WEIGHT
    );
    overlay.reset_all();
    assert!(overlay.is_empty());
}

#[test]
fn lockout_checks_all_incumbents_before_stealing() {
    let mut reg = Registry::new();
    let a = register(&mut reg, "open", screen("files"), Rebindable);
    let b = register(&mut reg, "save", screen("files"), Protected);
    let c = register(&mut reg, "list", screen("files"), Rebindable);
    let mut defaults = Keymap::new();
    let k = key("Ctrl+S");
    defaults.bind([k], c.clone(), ParamValues::new(), 0).bind(
        [k],
        b.clone(),
        ParamValues::new(),
        1,
    );
    let mut overlay = KeymapOverlay::default();
    assert!(would_empty_protected(&reg, &defaults, &b, &[k]));
    assert_eq!(
        overlay.unbind_all(&defaults, &reg, &b),
        Err(Error::ProtectedCannotBeEmpty)
    );
    assert_eq!(
        overlay.remove_binding(&defaults, &reg, &b, &[k]),
        Err(Error::ProtectedCannotBeEmpty)
    );
    assert_eq!(
        overlay.replace_primary(&defaults, &reg, &a, k, true),
        Err(Error::WouldEmptyProtected {
            incumbent: b.clone()
        })
    );
    assert!(overlay.is_empty());
    overlay
        .add_secondary(&defaults, &reg, &b, key("F5"), false)
        .unwrap();
    overlay.add_secondary(&defaults, &reg, &a, k, true).unwrap();
    let effective = overlay.apply(&defaults, &reg);
    assert_eq!(effective.primary_label(&b).unwrap(), "F5");
    assert!(effective.bindings_for(&c).is_empty());
    assert_eq!(
        effective.resolve(&[k], |_| true),
        Match::Found(a, ParamValues::new())
    );
    assert_eq!(
        overlay.remove_binding(&defaults, &reg, &b, &[key("F5")]),
        Err(Error::ProtectedCannotBeEmpty)
    );
}

#[test]
fn read_only_refuses_direct_and_indirect_edits() {
    let mut reg = Registry::new();
    let a = register(&mut reg, "open", screen("files"), ReadOnly);
    let b = register(&mut reg, "close", screen("files"), Rebindable);
    let mut defaults = Keymap::new();
    defaults.bind([key("F1")], a.clone(), ParamValues::new(), 9);
    let mut overlay = KeymapOverlay::default();
    for result in [
        overlay.replace_primary(&defaults, &reg, &a, key("F2"), false),
        overlay.add_secondary(&defaults, &reg, &a, key("F2"), false),
        overlay.remove_binding(&defaults, &reg, &a, &[key("F1")]),
        overlay.unbind_all(&defaults, &reg, &a),
        overlay.replace_primary(&defaults, &reg, &b, key("F1"), true),
    ] {
        assert_eq!(result, Err(Error::ReadOnlyAction));
    }
    assert!(overlay.is_empty());
    assert_eq!(
        validate_binding_candidate(&Registry::new(), &defaults, &b, key("F1")),
        Err(Error::UnknownAction)
    );
}

#[test]
fn text_guard_and_capture_controls_are_distinct() {
    let mut reg = Registry::new();
    let a = register(&mut reg, "edit", text(), Rebindable);
    let defaults = Keymap::new();
    let mut overlay = KeymapOverlay::default();
    for k in ["a", "Shift+A", "Space", "Shift+Space"] {
        assert_eq!(
            overlay.add_secondary(&defaults, &reg, &a, key(k), false),
            Err(Error::TextInputBareChar)
        );
    }
    for k in ["Enter", "Esc"] {
        assert!(is_reserved_capture_key(key(k)));
        assert!(validate_general_binding(&reg, &defaults, &a, key(k)).is_ok());
        assert_eq!(
            overlay.replace_primary(&defaults, &reg, &a, key(k), false),
            Err(Error::ReservedCaptureKey)
        );
    }
    assert!(overlay.is_empty());
    for k in [
        "Ctrl+A",
        "Alt+A",
        "F2",
        "Ctrl+Shift+K",
        "Shift+Enter",
        "Ctrl+Esc",
    ] {
        overlay
            .add_secondary(&defaults, &reg, &a, key(k), false)
            .unwrap();
    }
    assert_eq!(overlay.get(&a).unwrap().len(), 6);
}

#[test]
fn steal_only_changes_same_scope() {
    let mut reg = Registry::new();
    let a = register(&mut reg, "edit", screen("files"), Rebindable);
    let b = register(&mut reg, "open", screen("files"), Rebindable);
    let c = register(&mut reg, "other", screen("search"), Rebindable);
    let g = register(&mut reg, "global", ActionScope::everywhere(), Protected);
    let mut defaults = Keymap::new();
    let k = key("F1");
    defaults.bind([k], c.clone(), ParamValues::new(), 0);
    assert!(
        validate_binding_candidate(&reg, &defaults, &a, k)
            .unwrap()
            .is_empty()
    );
    defaults.bind([k], b.clone(), ParamValues::new(), 0).bind(
        [k],
        g.clone(),
        ParamValues::new(),
        0,
    );
    let conflicts = validate_binding_candidate(&reg, &defaults, &a, k).unwrap();
    assert_eq!(conflicts.len(), 2);
    assert_eq!(conflicts[0].kind, ConflictKind::HardSameScope);
    assert_eq!(
        conflicts[1].kind,
        ConflictKind::ShadowGlobalVsScreen { winner: g.clone() }
    );
    let mut overlay = KeymapOverlay::default();
    assert_eq!(
        overlay.add_secondary(&defaults, &reg, &a, k, false),
        Err(Error::SameScopeConflict {
            incumbent: b.clone()
        })
    );
    overlay.add_secondary(&defaults, &reg, &a, k, true).unwrap();
    assert!(overlay.get(&b).unwrap().is_empty());
    assert!(overlay.get(&c).is_none() && overlay.get(&g).is_none());
}

#[test]
fn raw_entries_fail_atomically_with_original_lines() {
    use OverlayIssueKind::*;
    let mut reg = Registry::new();
    let mut raw = BTreeMap::new();
    let mut defaults = Keymap::new();
    let mut expected = BTreeMap::new();
    for (line, name, scope, policy, keys, kind) in [
        (
            21,
            "protected",
            screen("files"),
            Protected,
            vec![],
            ProtectedCannotBeEmpty,
        ),
        (
            15,
            "text",
            text(),
            Rebindable,
            vec!["F2", "Shift+A"],
            TextInputBareChar,
        ),
        (
            37,
            "broken",
            screen("files"),
            Rebindable,
            vec!["F1", "bogus"],
            InvalidKey,
        ),
        (
            31,
            "empty",
            screen("files"),
            Rebindable,
            vec![""],
            InvalidKey,
        ),
        (
            48,
            "multi",
            screen("files"),
            Rebindable,
            vec!["Ctrl+K q"],
            MultiKeyChordUnsupported,
        ),
        (
            7,
            "fixed",
            screen("files"),
            ReadOnly,
            vec!["F3"],
            ReadOnlyAction,
        ),
    ] {
        let a = register(&mut reg, name, scope, policy);
        raw.insert(a.to_string(), entry(line, &keys));
        expected.insert(line, kind);
        defaults.bind([key("F9")], a, ParamValues::new(), 3);
    }
    raw.insert("broken".into(), entry(3, &["F1"]));
    expected.insert(3, InvalidAddress);
    raw.insert("action://files/unknown".into(), entry(11, &["F2"]));
    expected.insert(11, UnknownAction);
    let good = register(&mut reg, "good", screen("files"), Rebindable);
    let off = register(&mut reg, "off", screen("files"), Rebindable);
    raw.insert(good.to_string(), entry(51, &["Enter", "^k"]));
    raw.insert(off.to_string(), entry(52, &[]));
    defaults
        .bind([key("Ctrl+K")], good.clone(), ParamValues::new(), 0)
        .bind([key("Enter")], good.clone(), ParamValues::new(), 0);
    let (mut overlay, issues) = KeymapOverlay::from_raw_bindings(&raw, &reg);
    assert_eq!(issues.len(), expected.len());
    for issue in issues {
        assert_eq!(raw[&issue.address].line, issue.line);
        assert_eq!(expected.remove(&issue.line), Some(issue.kind));
    }
    assert_eq!(overlay.len(), 2);
    let effective = overlay.apply(&defaults, &reg);
    for b in defaults.bindings() {
        assert!(
            effective
                .bindings_for(&b.addr)
                .iter()
                .any(|e| e.chord == b.chord)
        );
    }
    assert_eq!(
        overlay.to_raw_bindings()[&good.to_string()],
        ["Enter", "Ctrl+K"]
    );
    assert!(overlay.to_raw_bindings()[&off.to_string()].is_empty());
    overlay.prune_defaults(&defaults);
    assert!(overlay.is_empty());
}

#[test]
fn migrated_wrap_override_replaces_defaults_and_yields_to_canonical_entry() {
    let mut reg = Registry::new();
    let old = ActionAddr::new("vibe.editor", "toggle.wrap").unwrap();
    let live = ActionAddr::new("vibe.editor.shell", "toggle.wrap").unwrap();
    reg.register(
        Action::builder(live.clone(), "Wrap", "Toggle wrap")
            .scope(text())
            .policy(Rebindable)
            .build(|_, _| Box::pin(async { Ok(InvokeOutcome::Done) }))
            .unwrap(),
    )
    .unwrap();
    reg.alias(old.clone(), live.clone()).unwrap();
    let mut defaults = Keymap::new();
    for name in ["Alt+Z", "Shift+F5"] {
        defaults.bind(
            [key(name)],
            live.clone(),
            Default::default(),
            BUILTIN_DEFAULT_WEIGHT,
        );
    }
    let mut raw = BTreeMap::from([(old.to_string(), entry(1, &["F3"]))]);
    for expected in ["F3", "F4"] {
        let (overlay, issues) = KeymapOverlay::from_raw_bindings(&raw, &reg);
        assert!(issues.is_empty());
        assert_eq!(overlay.len(), 1);
        let map = overlay.apply(&defaults, &reg);
        assert!(map.bindings_for(&old).is_empty());
        assert_eq!(map.bindings_for(&live).len(), 1);
        assert_eq!(map.bindings_for(&live)[0].chord, [key(expected)]);
        raw.insert(live.to_string(), entry(2, &["F4"]));
    }
}
