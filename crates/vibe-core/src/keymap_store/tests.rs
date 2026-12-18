use super::*;

fn fixture(source: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("keymap.toml");
    fs::write(&path, source).unwrap();
    (dir, path)
}

fn overrides() -> BTreeMap<String, Vec<String>> {
    BTreeMap::from([
        ("action://core/zen".into(), vec![]),
        (
            "action://vibe.tree/copy".into(),
            vec!["Alt+C".into(), "Ctrl+C".into()],
        ),
    ])
}

#[test]
fn missing_load_and_empty_save_leave_parent_absent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings/keymap.toml");
    let loaded = load_keymap_file(&path);
    assert_eq!(loaded.path, path);
    assert!(!loaded.existed && !loaded.syntax_corrupt);
    assert!(loaded.issues.is_empty() && loaded.entries.is_empty());
    assert!(loaded.raw_source.is_none());
    assert!(!path.parent().unwrap().exists());
    let result = reset_all_keymap_file(&path, &loaded, &BTreeSet::new()).unwrap();
    assert_eq!(result, SaveOutcome::default());
    assert!(!path.parent().unwrap().exists());
}

#[test]
fn first_save_round_trips_unbind_and_shortcuts_then_reset_deletes_diff() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings/keymap.toml");
    let desired = overrides();
    let keep = BTreeSet::new();
    let result = save_keymap_file(&path, &load_keymap_file(&path), &desired, &keep).unwrap();
    assert!(result.wrote && result.backup_path.is_none());
    let loaded = load_keymap_file(&path);
    assert!(loaded.existed && !loaded.syntax_corrupt && loaded.issues.is_empty());
    assert_eq!(loaded.entries.len(), 2);
    for (i, (key, keys)) in desired.iter().enumerate() {
        assert_eq!(loaded.entries[key].line, 4 + i);
        assert_eq!(&loaded.entries[key].keys, keys);
    }
    assert!(
        !save_keymap_file(&path, &loaded, &desired, &keep)
            .unwrap()
            .wrote
    );
    assert!(reset_all_keymap_file(&path, &loaded, &keep).unwrap().wrote);
    assert!(!path.exists());
}

#[test]
fn malformed_entries_keep_their_lines_comments_and_valid_siblings() {
    let bad = "# keep me\nwrong = 42 # old\nmixed = ['A', 9]";
    let source = format!("# é\nschema = 1\n[bindings]\nfirst = [\n 'Z',\n]\n{bad}\nlast = []\n");
    let (_dir, path) = fixture(&source);
    let loaded = load_keymap_file(&path);
    assert!(!loaded.syntax_corrupt);
    assert_eq!(loaded.entries.len(), 2);
    assert_eq!(loaded.entries["first"].line, 4);
    assert_eq!(loaded.entries["last"].line, 10);
    assert_eq!(loaded.issues.len(), 2);
    for (issue, (name, line)) in loaded.issues.iter().zip([("wrong", 8), ("mixed", 9)]) {
        assert_eq!(issue.kind, KeymapFileIssueKind::InvalidBindingValue);
        assert_eq!(issue.line, Some(line));
        assert_eq!(issue.entry.as_deref(), Some(name));
    }
    let desired = BTreeMap::from([("first".into(), vec!["B".into()])]);
    let result = save_keymap_file(&path, &loaded, &desired, &BTreeSet::new()).unwrap();
    assert!(result.backup_path.is_none());
    assert!(fs::read_to_string(&path).unwrap().contains(bad));
    let after = load_keymap_file(&path);
    assert_eq!(after.entries["first"].keys, ["B"]);
    assert!(!after.entries.contains_key("last"));
    reset_all_keymap_file(&path, &after, &BTreeSet::new()).unwrap();
    assert!(fs::read_to_string(path).unwrap().contains(bad));
}

#[test]
fn unknown_action_survives_edit_and_reset_verbatim() {
    let extension = "# optional\n'action://ext/run'  = [ 'F9' ] # custom";
    let (_dir, path) = fixture(&format!(
        "schema = 1\n[bindings]\nknown = [] # note\n{extension}\n"
    ));
    let keep = BTreeSet::from(["action://ext/run".into()]);
    let desired = BTreeMap::from([("known".into(), vec!["A".into()])]);
    save_keymap_file(&path, &load_keymap_file(&path), &desired, &keep).unwrap();
    let edited = fs::read_to_string(&path).unwrap();
    assert!(edited.contains(extension));
    assert!(edited.contains("# note"));
    reset_all_keymap_file(&path, &load_keymap_file(&path), &keep).unwrap();
    assert!(fs::read_to_string(&path).unwrap().contains(extension));
    assert_eq!(load_keymap_file(&path).entries.len(), 1);
}

#[test]
fn syntax_error_is_backed_up_only_on_explicit_save_or_reset() {
    let source = "schema = 1\r\n[bindings]\r\nok = []\r\nbad = ?\r\n";
    for reset in [true, false] {
        let (dir, path) = fixture(source);
        let backup = dir.path().join("keymap.toml.bak");
        let loaded = load_keymap_file(&path);
        assert!(loaded.syntax_corrupt && loaded.entries.is_empty());
        assert_eq!(loaded.issues[0].kind, KeymapFileIssueKind::SyntaxError);
        assert_eq!(loaded.issues[0].line, Some(4));
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
        assert!(!backup.exists());
        let result = if reset {
            reset_all_keymap_file(&path, &loaded, &BTreeSet::new())
        } else {
            save_keymap_file(&path, &loaded, &overrides(), &BTreeSet::new())
        }
        .unwrap();
        assert_eq!(result.backup_path.as_ref(), Some(&backup));
        assert_eq!(fs::read_to_string(backup).unwrap(), source);
        let after = load_keymap_file(&path);
        assert_eq!(after.existed, !reset);
        assert!(after.issues.is_empty());
        assert_eq!(after.entries.len(), if reset { 0 } else { 2 });
    }
}

#[test]
fn missing_or_future_schema_requires_backup() {
    for (source, line) in [
        ("# future\n\nschema = 99\n[bindings]\nx = []", 3),
        ("[bindings]\nx = []", 1),
    ] {
        let (dir, path) = fixture(source);
        let loaded = load_keymap_file(&path);
        assert!(loaded.syntax_corrupt && loaded.entries.is_empty());
        assert_eq!(
            loaded.issues[0].kind,
            KeymapFileIssueKind::UnsupportedSchema
        );
        assert_eq!(loaded.issues[0].line, Some(line));
        let backup = dir.path().join("keymap.toml.bak");
        assert!(!backup.exists());
        save_keymap_file(&path, &loaded, &overrides(), &BTreeSet::new()).unwrap();
        assert_eq!(fs::read_to_string(backup).unwrap(), source);
        assert!(load_keymap_file(&path).issues.is_empty());
    }
}

#[test]
fn absent_table_is_valid_but_scalar_has_a_diagnostic() {
    let (_dir, path) = fixture("schema = 1\n");
    assert!(load_keymap_file(&path).issues.is_empty());
    fs::write(&path, "schema = 1\n\nbindings = false\n").unwrap();
    let loaded = load_keymap_file(&path);
    assert!(!loaded.syntax_corrupt);
    assert_eq!(
        loaded.issues[0].kind,
        KeymapFileIssueKind::InvalidBindingsTable
    );
    assert_eq!(loaded.issues[0].line, Some(3));
}

#[test]
fn failed_backup_leaves_source_in_place() {
    let (dir, path) = fixture("?");
    fs::create_dir(dir.path().join("keymap.toml.bak")).unwrap();
    assert!(reset_all_keymap_file(&path, &load_keymap_file(&path), &BTreeSet::new()).is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), "?");
}

#[test]
fn unreadable_or_changed_source_is_not_overwritten() {
    let (_dir, path) = fixture("schema = 1\n");
    let loaded = load_keymap_file(&path);
    fs::write(&path, "schema = 1\n# new edit").unwrap();
    assert!(reset_all_keymap_file(&path, &loaded, &BTreeSet::new()).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "schema = 1\n# new edit");
    fs::write(&path, [0xff]).unwrap();
    let unreadable = load_keymap_file(&path);
    assert_eq!(unreadable.issues[0].kind, KeymapFileIssueKind::ReadError);
    assert!(save_keymap_file(&path, &unreadable, &overrides(), &BTreeSet::new()).is_err());
    assert_eq!(fs::read(path).unwrap(), [0xff]);
}
