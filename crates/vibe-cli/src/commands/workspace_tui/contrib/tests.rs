use super::super::tui_store::contrib::{ContribArea, EVERYTHING_AREA_ID, ManagedPackage};
use super::modals::Modal;
use super::*;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}
fn press(state: &mut ContribState, code: KeyCode) -> Outcome {
    state.handle(key(code), UiLang::En)
}
fn package(dir: &std::path::Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::create_dir_all(&path).unwrap();
    std::fs::write(
        path.join("vibe.toml"),
        format!("[package]\ngroup = 'org.example'\nname = '{name}'\nversion = '1.0.0'\nkind='flow'\nlicense='UPL-1.0'\n"),
    )
    .unwrap();
    path
}
fn synthetic() -> ContribState {
    let mut state = ContribState::default();
    for i in 0..40 {
        state.store.manage(
            ManagedPackage {
                id: format!("pkg-{i}"),
                path: format!("/workspace/package-{i}"),
                staged: false,
            },
            Some(EVERYTHING_AREA_ID),
        );
    }
    for i in 0..15 {
        state.store.areas.push(ContribArea {
            id: format!("area-{i}"),
            name: format!("Area {i}"),
            package_ids: state
                .store
                .managed_packages
                .iter()
                .map(|p| p.id.clone())
                .collect(),
            unstaged_package_ids: Vec::new(),
        });
    }
    state
}

#[test]
fn activate_and_draw_are_read_only() {
    let dir = tempfile::tempdir().unwrap();
    let layout = TuiStoreLayout::from_settings_dir(dir.path());
    let mut state = ContribState::default();
    state.activate(&layout);
    let rect = Rect::new(0, 0, 110, 30);
    let mut buf = Buffer::empty(rect);
    state.draw(rect, &mut buf, &Theme::default(), UiLang::En);
    assert!(!layout.contrib_file().exists());
    assert_eq!(state.selected_area_id(), EVERYTHING_AREA_ID);
    press(&mut state, KeyCode::Char('d'));
    assert!(layout.contrib_file().exists());
}
#[test]
fn staging_is_independent_per_area_and_roundtrips() {
    let dir = tempfile::tempdir().unwrap();
    let layout = TuiStoreLayout::from_settings_dir(dir.path());
    let mut state = synthetic();
    state.layout = Some(layout.clone());
    state.focus("area-2", Some("pkg-3"));
    press(&mut state, KeyCode::Char(' '));
    assert!(!state.store.is_staged_in("area-2", "pkg-3"));
    assert!(state.store.is_staged_in(EVERYTHING_AREA_ID, "pkg-3"));
    let loaded = ContribStore::load(&layout);
    assert!(!loaded.is_staged_in("area-2", "pkg-3"));
    press(&mut state, KeyCode::Char('u'));
    assert!(state.store.areas[4].unstaged_package_ids.len() == 40);
    press(&mut state, KeyCode::Char('a'));
    assert!(state.store.areas[4].unstaged_package_ids.is_empty());
    press(&mut state, KeyCode::Char('d'));
    assert_eq!(ContribStore::load(&layout).default_area_id, "area-2");
    state.focus(EVERYTHING_AREA_ID, None);
    press(&mut state, KeyCode::Char('d'));
    assert_eq!(
        ContribStore::load(&layout).default_area_id,
        EVERYTHING_AREA_ID
    );
}
#[test]
fn scalable_filter_folds_and_search_focus() {
    let mut state = synthetic();
    state.focus("area-14", None);
    press(&mut state, KeyCode::Char('z'));
    assert_eq!(state.folded.len(), 16);
    press(&mut state, KeyCode::Char('/'));
    for c in "package-39".chars() {
        press(&mut state, KeyCode::Char(c));
    }
    assert_eq!(state.visible_packages(), ["pkg-39"]);
    assert_eq!(state.visible_areas().len(), 16);
    press(&mut state, KeyCode::Esc);
    assert!(state.filter.is_empty());
    assert!(state.focus("area-8", Some("pkg-32")));
    assert_eq!(state.selected_package_id(), Some("pkg-32"));
    assert!(!state.focus("absent", None));
    assert!(!state.focus("area-8", Some("absent")));
}
#[test]
fn bounded_scan_skips_symlinks_and_derived_folders() {
    let dir = tempfile::tempdir().unwrap();
    package(dir.path(), "one");
    package(&dir.path().join("nested"), "two");
    package(&dir.path().join("vibedeps"), "ignored");
    #[cfg(unix)]
    std::os::unix::fs::symlink(dir.path(), dir.path().join("loop")).unwrap();
    let result = helpers::scan(dir.path()).unwrap();
    assert_eq!(result.packages.len(), 2);
    assert!(!result.truncated);
    assert!(helpers::pasted_path(&format!("'{}'", dir.path().display())).is_ok());
    assert!(helpers::pasted_path("bad\npath").is_err());
    assert!(helpers::pasted_path("/tmp/../other").is_err());
    assert!(helpers::pasted_path("'").is_err());
}
#[test]
fn add_single_enter_advances_and_only_explicit_ok_saves() {
    let dir = tempfile::tempdir().unwrap();
    let path = package(dir.path(), "one");
    let mut state = ContribState::default();
    press(&mut state, KeyCode::Char('+'));
    if let Some(Modal::Add { value, .. }) = &mut state.modal {
        *value = path.to_string_lossy().into_owned();
    }
    press(&mut state, KeyCode::Enter);
    assert!(state.store.managed_packages.is_empty());
    assert!(matches!(state.modal, Some(Modal::Add { focus: 2, .. })));
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.store.managed_packages.len(), 1);
    assert!(state.modal.is_none());
    state.focus(EVERYTHING_AREA_ID, Some("pkg-1"));
    assert_eq!(
        press(&mut state, KeyCode::Enter),
        Outcome::OpenProject(path)
    );
}
#[test]
fn area_crud_and_default_everything_cannot_be_removed() {
    let mut state = ContribState::default();
    press(&mut state, KeyCode::Char('x'));
    assert!(state.modal.is_none());
    press(&mut state, KeyCode::Char('r'));
    assert!(state.modal.is_none());
    press(&mut state, KeyCode::Char('n'));
    for c in "Release".chars() {
        press(&mut state, KeyCode::Char(c));
    }
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.store.areas.len(), 2);
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.store.areas.len(), 3);
    press(&mut state, KeyCode::Char('d'));
    press(&mut state, KeyCode::Char('x'));
    press(&mut state, KeyCode::Enter); // safe default is Cancel
    assert_eq!(state.store.areas.len(), 3);
    press(&mut state, KeyCode::Char('x'));
    press(&mut state, KeyCode::Right);
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.store.areas.len(), 2);
    assert_eq!(state.store.default_area_id, EVERYTHING_AREA_ID);
}
#[test]
fn member_draft_survives_nested_add_cancel() {
    let mut state = synthetic();
    state.focus("area-1", None);
    press(&mut state, KeyCode::Char('m'));
    press(&mut state, KeyCode::Enter); // toggle first, no submit
    let before = match &state.modal {
        Some(Modal::Members { checked, .. }) => checked.clone(),
        _ => panic!("members"),
    };
    press(&mut state, KeyCode::Tab);
    press(&mut state, KeyCode::Enter); // nested + path
    assert!(matches!(state.modal, Some(Modal::Add { .. })));
    press(&mut state, KeyCode::Esc);
    assert!(matches!(&state.modal, Some(Modal::Members { checked, .. }) if *checked == before));
    press(&mut state, KeyCode::Tab); // OK
    press(&mut state, KeyCode::Enter);
    assert!(
        !state
            .store
            .areas
            .iter()
            .find(|a| a.id == "area-1")
            .unwrap()
            .package_ids
            .contains(&"pkg-0".into())
    );
}
#[test]
fn deploy_uses_entire_area_not_filtered_subset_and_skips_unstaged() {
    let mut state = synthetic();
    state.focus("area-2", Some("pkg-3"));
    press(&mut state, KeyCode::Char(' '));
    state.filter = "package-39".into();
    let Outcome::Deploy {
        area_id,
        package_ids,
    } = press(&mut state, KeyCode::Char('P'))
    else {
        panic!("deploy")
    };
    assert_eq!(area_id, "area-2");
    assert_eq!(package_ids.len(), 39);
    assert!(!package_ids.contains(&"pkg-3".into()));
}
