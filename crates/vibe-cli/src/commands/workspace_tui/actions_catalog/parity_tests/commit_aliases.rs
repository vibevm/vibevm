#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::actions_catalog::user_keymap::UserKeymapState;
use std::fs;

#[test]
fn legacy_bindings_migrate_only_to_marks_on_explicit_save() {
    let b = WorkspaceActionBundle::build();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("keymap.toml");
    for (group, old) in [
        ("vibe.commit", "check"),
        ("vibe.commit.diff", "stage.toggle"),
    ] {
        let legacy = format!("action://{group}/{old}");
        let mark = ActionAddr::new(group, "mark").unwrap();
        let stage = ActionAddr::new(group, "stage").unwrap();
        let read = || UserKeymapState::from_path(path.clone(), &b);
        let keys = |state: &UserKeymapState, addr: &ActionAddr| {
            state
                .effective_keymap()
                .bindings_for(addr)
                .iter()
                .map(|b| format_chord(&b.chord))
                .collect::<Vec<_>>()
        };
        let source = format!("schema = 1\n[bindings]\n\"{legacy}\" = [\"F12\"]\n");
        fs::write(&path, &source).unwrap();
        let mut state = read();
        assert!(state.issues().is_empty());
        assert_eq!(keys(&state, &mark), ["F12"]);
        assert_eq!(keys(&state, &stage), ["Space"]);
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
        state
            .replace_primary(&b, &mark, Key::parse("F11").unwrap(), false)
            .unwrap();
        let saved = fs::read_to_string(&path).unwrap();
        assert!(!saved.contains(&legacy));
        assert!(saved.contains(&mark.to_string()));
        assert_eq!(keys(&read(), &mark), ["F11"]);
        state.unbind_all(&b, &mark).unwrap();
        assert!(keys(&read(), &mark).is_empty());
        state.reset_one(&b, &mark).unwrap();
        assert_eq!(keys(&read(), &mark)[0], "Space");
        for (binding, expected) in [("[]", vec![]), ("[\"F10\"]", vec!["F10"])] {
            fs::write(
                &path,
                format!("{source}\"{mark}\" = {binding}\n\"{stage}\" = [\"F7\"]\n"),
            )
            .unwrap();
            assert_eq!(keys(&read(), &mark), expected);
            assert_eq!(keys(&read(), &stage), ["F7"]);
        }
        fs::write(&path, source.replace("[\"F12\"]", "[]")).unwrap();
        assert!(keys(&read(), &mark).is_empty());
        assert_eq!(keys(&read(), &stage), ["Space"]);
        fs::write(&path, source.replace("F12", "bad-key")).unwrap();
        let mut invalid = read();
        assert_eq!(invalid.issues()[0].entry.as_ref(), Some(&legacy));
        invalid.reset_all(&b).unwrap();
        assert!(fs::read_to_string(&path).unwrap().contains("bad-key"));
    }
}
