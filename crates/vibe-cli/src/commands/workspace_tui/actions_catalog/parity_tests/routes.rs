#![deny(unsafe_code)]

use super::*;
use std::collections::BTreeMap;

// Audited input routes, not presentation order. One section per focus, with
// aliases separated by commas and successive strokes separated by a space.
// The unbound marker denotes an action available only through the menu.
mod changes;
mod files;
mod supplemental;
mod workspace;

#[test]
fn exact_routes_in_both_directions() {
    let b = WorkspaceActionBundle::build();
    let mut actual = BTreeMap::new();
    for addr in &b.order {
        let scope = b.registry.get(addr).unwrap().scope().id;
        let chords = b
            .keymap
            .bindings_for(addr)
            .iter()
            .map(|v| v.chord.to_vec())
            .collect::<Vec<_>>();
        assert!(actual.insert(addr.to_string(), (scope, chords)).is_none());
    }
    let mut editor = BTreeMap::new();
    for (stroke, cmd) in tree::ui::editor::keymap::Keymap::default_editor().bindings() {
        // Shared wrap and marks bindings are checked in supplemental.
        use tree::ui::editor::command::EditorCommand::{ToggleSpecialChars, ToggleWrap};
        if matches!(cmd, ToggleWrap | ToggleSpecialChars) {
            continue;
        }
        let addr = ActionAddr::new("vibe.editor", source::command(cmd).unwrap().0).unwrap();
        editor
            .entry(addr.to_string())
            .or_insert_with(Vec::new)
            .push(source::key(stroke));
    }
    for (addr, keys) in editor {
        let (scope, chords) = actual.get_mut(&addr).unwrap();
        assert_eq!(*scope, "editor.source");
        for k in keys {
            let i = chords.iter().position(|v| v == &[k]).unwrap();
            chords.remove(i);
        }
        if chords.is_empty() {
            actual.remove(&addr);
        }
    }
    let mut section = None;
    for line in files::ROUTES
        .lines()
        .chain(changes::ROUTES.lines())
        .chain(workspace::ROUTES.lines())
        .chain(supplemental::ROUTES.lines())
        .filter(|s| !s.is_empty())
    {
        if line.starts_with('[') {
            section = line[1..line.len() - 1].split_once(' ');
            continue;
        }
        let (scope, group) = section.unwrap();
        let (name, aliases) = line.split_once(' ').unwrap();
        let addr = ActionAddr::new(group, name).unwrap().to_string();
        let (got, mut chords) = actual
            .remove(&addr)
            .unwrap_or_else(|| panic!("missing {addr}"));
        assert_eq!(got, scope, "{addr}");
        if aliases != "unbound" {
            for alias in alternatives(aliases) {
                let expected = parse_chord(alias).unwrap();
                let i = chords
                    .iter()
                    .position(|k| *k == expected)
                    .unwrap_or_else(|| panic!("missing {alias} for {addr}"));
                chords.remove(i);
            }
        }
        assert!(chords.is_empty(), "unexpected {chords:?} for {addr}");
    }
    assert!(actual.is_empty(), "unverified routes: {:?}", actual.keys());
}
