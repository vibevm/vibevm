#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-catalog");
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};
use vibe_app::{
    EventKind, HomeEvent, Index, LauncherCatalog, LauncherUsage, SettingsRoot, Storage,
    SystemCatalogCache, SystemOrigin, SystemScanEnv, Usage, UserLauncher, UserLaunchers,
    launcher_listing_all, listing_all_with_system,
};

fn fixture(root: &Path) -> SystemScanEnv {
    let bin = root.join("bin");
    let apps = root.join("apps");
    fs::create_dir(&bin).unwrap();
    fs::create_dir(&apps).unwrap();
    for name in ["htop", "editor", "managed"] {
        let path = bin.join(if cfg!(windows) {
            format!("{name}.exe")
        } else {
            name.into()
        });
        fs::write(&path, "").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    fs::write(bin.join("ignore.txt"), "").unwrap();
    fs::write(apps.join("edit.desktop"),"[Desktop Entry]\nType=Application\nName=Edit\nExec=editor --new %F\nTerminal=false\nCategories=Office;Utility;\nKeywords=text;\n[Desktop Action test]\nName=Ignored\n").unwrap();
    for flag in ["NoDisplay", "Hidden"] {
        fs::write(
            apps.join(format!("{flag}.desktop")),
            format!("[Desktop Entry]\nName=Skip\nExec=skip\n{flag}=true"),
        )
        .unwrap()
    }
    fs::write(
        apps.join("managed.desktop"),
        "[Desktop Entry]\nName=Managed\nExec=managed",
    )
    .unwrap();
    SystemScanEnv {
        vibe_managed_exes: [bin.join(if cfg!(windows) {
            "managed.exe"
        } else {
            "managed"
        })]
        .into(),
        path_dirs: vec![bin],
        xdg_application_dirs: vec![apps],
        ..Default::default()
    }
}
#[test]
fn system_catalog_w3m_is_terminal() {
    let dir = tempfile::tempdir().unwrap();
    let env = fixture(dir.path());
    let bin = &env.path_dirs[0];
    let exe = |name: &str| bin.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    fs::rename(exe("htop"), exe("w3m")).unwrap();
    assert!(
        env.scan()
            .iter()
            .any(|r| r.key == "system:path:w3m" && r.terminal)
    );
}
#[test]
fn injected_only() {
    let dir = tempfile::tempdir().unwrap();
    let env = fixture(dir.path());
    let rows = env.scan();
    assert_eq!(rows.len(), 2, "{rows:?}");
    let edit = &rows[0];
    assert_eq!(edit.origin, SystemOrigin::DesktopEntry);
    assert_eq!(edit.name, "Edit");
    assert!(!edit.terminal);
    assert_eq!(edit.categories, ["Office", "Utility"]);
    assert_eq!(edit.keywords, ["text"]);
    assert_eq!(edit.args, ["--new"]);
    assert_eq!(rows[1].key, "system:path:htop");
    assert!(rows[1].terminal);
    assert!(rows.iter().all(|r| r.executable.starts_with(dir.path())));
}
#[test]
fn listing_is_opt_in() {
    let dir = tempfile::tempdir().unwrap();
    let env = fixture(dir.path());
    let settings = SettingsRoot::new(dir.path());
    let key = "system:path:htop".to_owned();
    let event = HomeEvent::new(EventKind::CollectionsChanged);
    let mut user = UserLaunchers::load(&settings).unwrap();
    user.pins.favorites.push(key.clone());
    user.launchers.push(UserLauncher {
        key: key.clone(),
        hidden: true,
        ..Default::default()
    });
    user.save(&settings, &event).unwrap();
    let mut usage = Usage::load(&settings).unwrap();
    usage.launchers.insert(
        key.clone(),
        LauncherUsage {
            starts: 7,
            ..Default::default()
        },
    );
    usage.save(&settings, &event).unwrap();
    let catalog = LauncherCatalog::load(&settings).unwrap();
    let storage = Storage::load(&settings).unwrap();
    let index = Index::default();
    let ordinary = launcher_listing_all(&index, &storage, &catalog, None, false);
    assert!(ordinary.system.is_none());
    assert!(
        serde_json::to_value(ordinary)
            .unwrap()
            .get("system")
            .is_none()
    );
    let list = |env: &SystemScanEnv| {
        listing_all_with_system(&index, &storage, &catalog, None, false, Some(env))
    };
    assert_eq!(
        serde_json::to_value(list(&SystemScanEnv::default())).unwrap()["system"],
        serde_json::json!([])
    );
    let rows = list(&env).system.unwrap();
    let row = rows.iter().find(|row| row.key == key).unwrap();
    assert_eq!(row.pinned.len(), 1);
    assert!(row.hidden_by.is_some());
    assert_eq!(row.usage.starts, 7);
}
#[test]
fn stale_while_scanning() {
    let dir = tempfile::tempdir().unwrap();
    let env = fixture(dir.path());
    let cache = SystemCatalogCache::default();
    cache.refresh_in_background(env.clone()).join().unwrap();
    let slow = SystemScanEnv {
        path_dirs: vec![env.path_dirs[0].clone(); 2000],
        ..Default::default()
    };
    let worker = cache.refresh_in_background(slow);
    let start = Instant::now();
    let stale = cache.snapshot_immediate();
    assert!(start.elapsed() < Duration::from_millis(5));
    assert_eq!(stale.revision, 1);
    assert_eq!(stale.entries.len(), 2);
    worker.join().unwrap();
    let fresh = cache.snapshot_immediate();
    assert_eq!(fresh.revision, 2);
    assert_eq!(fresh.entries.len(), 3);
}
#[test]
fn platform_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let contents = root.join("Text.app/Contents");
    fs::create_dir_all(&contents).unwrap();
    fs::write(contents.join("Info.plist"),"<plist><dict><key>CFBundleExecutable</key><string>text</string><key>CFBundleName</key><string>Text Editor</string></dict></plist>").unwrap();
    let start = root.join("Programs");
    fs::create_dir(&start).unwrap();
    let mut link = vec![0u8; 76];
    link[0] = 76;
    link[20] = 8;
    link.extend_from_slice(b"\x08\x00tool.exe");
    fs::write(start.join("Tool.lnk"), link).unwrap();
    let env = SystemScanEnv {
        macos_app_dirs: vec![root.into()],
        windows_start_menu_dirs: vec![root.into()],
        ..Default::default()
    };
    let rows = env.scan();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].name, "Text Editor");
    assert_eq!(rows[1].executable, start.join("tool.exe"));
}
