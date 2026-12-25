specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-catalog");

use vibe_app::{
    HostProcesses, LauncherChange, LauncherKey, PinTarget, ProcessTable, SettingsRoot, Usage,
    UserLaunchers, app_pin, app_unpin, launcher_override, split_launcher_key,
};

const KEY: &str = "system:path:htop";
const INSTALLED: &str = "org.example/x@1.0.0#main";

#[test]
fn host_processes_is_a_public_process_table() {
    let _: &dyn ProcessTable = &HostProcesses;
}

#[test]
fn keys_round_trip_without_changing_the_installed_splitter() {
    let installed = LauncherKey::parse(INSTALLED).unwrap();
    assert_eq!(
        installed,
        LauncherKey::Installed {
            package: "org.example/x@1.0.0".into(),
            id: "main".into()
        }
    );
    assert!(!installed.is_system());
    assert_eq!(installed.as_key(), INSTALLED);
    let system = LauncherKey::parse(KEY).unwrap();
    assert_eq!(
        system,
        LauncherKey::System {
            origin: "path".into(),
            slug: "htop".into()
        }
    );
    assert!(system.is_system());
    assert_eq!(system.as_key(), KEY);
    assert_eq!(split_launcher_key(KEY), None);
    for key in [
        "system::htop",
        "system:path:",
        "system:path:a:b",
        "system:path:a#b",
        "system: :x",
    ] {
        assert_eq!(LauncherKey::parse(key), None);
    }
}

#[test]
fn system_pins_and_visibility_need_no_installation() {
    let dir = tempfile::tempdir().unwrap();
    let settings = SettingsRoot::new(dir.path());
    assert!(app_pin(&settings, INSTALLED, PinTarget::Taskbar).is_err());
    assert!(app_pin(&settings, "system:path:", PinTarget::Taskbar).is_err());
    app_pin(&settings, KEY, PinTarget::Taskbar).unwrap();
    launcher_override(&settings, KEY, LauncherChange::Hide).unwrap();
    let layer = UserLaunchers::load(&settings).unwrap();
    assert_eq!(layer.pins_of(KEY), [PinTarget::Taskbar]);
    assert!(layer.launcher(KEY).unwrap().hidden);
    launcher_override(&settings, KEY, LauncherChange::Show).unwrap();
    app_unpin(&settings, KEY, PinTarget::Taskbar).unwrap();
    let layer = UserLaunchers::load(&settings).unwrap();
    assert!(layer.launcher(KEY).is_none());
    assert!(layer.pins_of(KEY).is_empty());
}

#[test]
fn usage_context_survives_count_only_starts() {
    let dir = tempfile::tempdir().unwrap();
    let settings = SettingsRoot::new(dir.path());
    let first = Usage::record_start(&settings, INSTALLED).unwrap();
    assert_eq!(first.starts, 1);
    assert!(first.last_started.is_some());
    let old = Usage::load(&settings).unwrap();
    assert!(serde_json::to_value(old).unwrap().get("contexts").is_none());
    let args = Some(vec!["-d".to_owned(), "10".to_owned()]);
    let cwd = Some("/tmp".to_owned());
    let start =
        Usage::record_start_with_context(&settings, KEY, args.clone(), cwd.clone()).unwrap();
    assert_eq!(start.starts, 1);
    assert_eq!(Usage::record_start(&settings, KEY).unwrap().starts, 2);
    let usage = Usage::load(&settings).unwrap();
    assert_eq!(usage.of(INSTALLED), first);
    assert!(usage.context(INSTALLED).is_none());
    assert_eq!(usage.of(KEY).starts, 2);
    let context = usage.context(KEY).unwrap();
    assert_eq!(context.last_args, args);
    assert_eq!(context.last_cwd, cwd);
}
