use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use vibe_core::manifest::{LauncherDecl, LauncherKind, PublicCommandDecl};
use vibe_exe_runner_kit::{LauncherMode, LauncherScope};

use crate::catalog::HomeEvent;
use crate::error::AppError;
use crate::error_runners::RunnerError;
use crate::export::{
    ExportOptions, ExportRequest, SystemPlatform, SystemTargets, default_linux_system_libexec_dir,
    default_system_cli_dir, default_system_menu_root, export_system_with_options,
    preflight_writable_dirs, remove_system, remove_system_with_options, system_cli_path,
    user_launchers_dir,
};
use crate::index::{AuthoredCommands, Index, Installation, Location, Method, PackageCoordinate};
use crate::operations::{OperationContext, RemoveRequest, uninstall};
use crate::runners::RunnersLedger;
use crate::settings::SettingsRoot;
use crate::storage::{
    DEFAULT_LIBRARY, add as storage_add, create_library, relocate as storage_move,
};

const PKG_KEY: &str = "org.example/demo@1.0.0";

fn sample_installation(library: &str, directory: &str) -> Installation {
    Installation {
        content_hash: None,
        source_evidence: None,
        secret_origins: Default::default(),
        configuration: None,
        pending: None,
        slot: "demo".into(),
        package: PackageCoordinate {
            group: "org.example".into(),
            name: "demo".into(),
            version: "1.0.0".into(),
        },
        option: "zip".into(),
        platform: "linux".into(),
        arch: "x86_64".into(),
        method: Method::Zip,
        location: Location::Owned {
            library: library.into(),
            directory: directory.into(),
        },
        portable: true,
        system_launcher: Some(true),
        launchers: vec![LauncherDecl {
            id: "main".into(),
            name: "Demo App".into(),
            executable: "$app_bin/demo".into(),
            kind: Some(LauncherKind::Gui),
            menu: Some(true),
            default: true,
            ..LauncherDecl::default()
        }],
        public_commands: vec![PublicCommandDecl {
            name: "demo".into(),
            launcher: "main".into(),
        }],
        path_dirs: Vec::new(),
        version_file: Vec::new(),
        template: None,
        migrations: Vec::new(),
        migrated: Vec::new(),
        extras: Vec::new(),
        commands: AuthoredCommands::default(),
        features: Vec::new(),
        parameters: Default::default(),
        license: None,
        icon: None,
        menu: Default::default(),
        steps: Vec::new(),
        lifecycle: Default::default(),
    }
}

fn setup_installed_home(dir: &Path) -> SettingsRoot {
    let settings = SettingsRoot::new(&dir.join("home"));
    create_library(&settings.default_library_path(), DEFAULT_LIBRARY).unwrap();
    let app_bin = settings.default_library_path().join("apps/demo/a/bin");
    fs::create_dir_all(&app_bin).unwrap();
    let exe = app_bin.join("demo");
    fs::write(&exe, b"#!/bin/sh\necho ok\n").unwrap();
    #[cfg(unix)]
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();

    let mut index = Index::default();
    index.installations.insert(
        PKG_KEY.into(),
        sample_installation(DEFAULT_LIBRARY, "apps/demo/a"),
    );
    index.set_default("demo", Some(PKG_KEY.into()));
    index
        .save(
            &settings,
            &HomeEvent::new(crate::catalog::EventKind::Updated),
        )
        .unwrap();
    settings
}

#[cfg(unix)]
struct RestorePermissions {
    path: PathBuf,
    mode: u32,
}

#[cfg(unix)]
impl Drop for RestorePermissions {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.path, fs::Permissions::from_mode(self.mode));
    }
}

#[test]
fn default_system_paths_cover_linux_macos_and_windows_without_ambient_env() {
    assert_eq!(
        default_system_menu_root(&SystemPlatform::Linux, None),
        Some(PathBuf::from("/usr/local/share"))
    );
    assert_eq!(
        default_system_menu_root(&SystemPlatform::Macos, None),
        Some(PathBuf::from("/Applications"))
    );
    assert_eq!(
        default_system_menu_root(&SystemPlatform::Windows, None),
        None
    );
    assert_eq!(
        default_system_menu_root(&SystemPlatform::Windows, Some(Path::new("C:/ProgramData"))),
        Some(PathBuf::from(
            "C:/ProgramData/Microsoft/Windows/Start Menu/Programs"
        ))
    );

    assert_eq!(
        default_system_cli_dir(&SystemPlatform::Linux, None),
        Some(PathBuf::from("/usr/local/bin"))
    );
    assert_eq!(
        default_system_cli_dir(&SystemPlatform::Macos, None),
        Some(PathBuf::from("/usr/local/bin"))
    );
    assert_eq!(
        default_system_cli_dir(&SystemPlatform::Windows, Some(Path::new("C:/ProgramData"))),
        Some(PathBuf::from("C:/ProgramData/vibevm/bin"))
    );

    assert_eq!(
        default_linux_system_libexec_dir(Path::new("/usr/local/share")),
        PathBuf::from("/usr/local/libexec/vibevm")
    );
    assert_eq!(
        system_cli_path(
            &SystemPlatform::Linux,
            Path::new("/usr/local/bin"),
            "demo",
            LauncherMode::Binary
        ),
        PathBuf::from("/usr/local/bin/demo")
    );
    assert_eq!(
        system_cli_path(
            &SystemPlatform::Windows,
            Path::new("C:/ProgramData/vibevm/bin"),
            "demo",
            LauncherMode::Binary
        ),
        PathBuf::from("C:/ProgramData/vibevm/bin/demo.exe")
    );
    assert_eq!(
        system_cli_path(
            &SystemPlatform::Windows,
            Path::new("C:/ProgramData/vibevm/bin"),
            "demo",
            LauncherMode::Script
        ),
        PathBuf::from("C:/ProgramData/vibevm/bin/demo.cmd")
    );

    let dir = tempfile::tempdir().unwrap();
    let settings = SettingsRoot::new(dir.path());
    assert_eq!(
        user_launchers_dir(&settings),
        dir.path().join("applications/launchers")
    );
}

#[cfg(unix)]
#[test]
fn system_scope_preflight_fails_closed_on_read_only_dir_before_any_write() {
    let dir = tempfile::tempdir().unwrap();
    let settings = setup_installed_home(dir.path());
    let writable_menu = dir.path().join("sys/share");
    let writable_libexec = dir.path().join("sys/libexec/vibevm");
    let readonly_cli = dir.path().join("sys/bin");
    fs::create_dir_all(&writable_menu).unwrap();
    fs::create_dir_all(&writable_libexec).unwrap();
    fs::create_dir_all(&readonly_cli).unwrap();
    fs::set_permissions(&readonly_cli, fs::Permissions::from_mode(0o555)).unwrap();
    let _guard = RestorePermissions {
        path: readonly_cli.clone(),
        mode: 0o755,
    };

    let targets = SystemTargets {
        platform: SystemPlatform::Linux,
        root: dir.path().join("user-share"),
        start: vec!["vibe".into(), "app".into(), "start".into(), "-g".into()],
    };
    let options = ExportOptions::default()
        .with_scope(LauncherScope::System)
        .with_system_menu_root(&writable_menu)
        .with_system_libexec_dir(&writable_libexec)
        .with_system_cli_dir(&readonly_cli);

    let err = export_system_with_options(
        &ExportRequest {
            settings: &settings,
            targets: &targets,
            collection: None,
            project_root: None,
            dry_run: false,
        },
        &options,
    )
    .unwrap_err();

    assert_eq!(err.code(), "system_launcher_permission_denied");
    assert!(matches!(
        err,
        AppError::Runner(RunnerError::SystemPermissionDenied { ref path })
            if path.contains(&readonly_cli.display().to_string())
    ));
    assert!(err.to_string().contains("--no-system-launcher"));
    assert!(err.to_string().contains("elevated shell"));

    // Fail-closed invariant: ZERO files created anywhere and neither exported.json
    // nor runners.toml was written.
    assert!(!writable_menu.join("applications").exists());
    assert!(fs::read_dir(&writable_libexec).unwrap().next().is_none());
    assert!(!settings.exported_path().exists());
    assert!(!settings.runners_path().exists());

    // Direct preflight check on nested non-existent path under read-only dir.
    let nested = readonly_cli.join("sub");
    let pre = preflight_writable_dirs(&[nested.clone()]).unwrap_err();
    assert!(matches!(
        pre,
        RunnerError::SystemPermissionDenied { ref path } if path == &nested.display().to_string()
    ));
}

#[cfg(unix)]
#[test]
fn remove_system_surfaces_permission_denied_instead_of_silently_ignoring() {
    let dir = tempfile::tempdir().unwrap();
    let settings = setup_installed_home(dir.path());
    let menu_root = dir.path().join("share");
    let targets = SystemTargets {
        platform: SystemPlatform::Linux,
        root: menu_root.clone(),
        start: vec!["vibe".into(), "app".into(), "start".into(), "-g".into()],
    };
    export_system_with_options(
        &ExportRequest {
            settings: &settings,
            targets: &targets,
            collection: None,
            project_root: None,
            dry_run: false,
        },
        &ExportOptions::default(),
    )
    .unwrap();

    let desktop_dir = menu_root.join("applications");
    let desktop_file = desktop_dir.join("vibe-org.example-demo-main.desktop");
    assert!(desktop_file.is_file());

    // Make the menu directory read-only so unlinking the .desktop file fails with EACCES.
    fs::set_permissions(&desktop_dir, fs::Permissions::from_mode(0o555)).unwrap();
    let _guard = RestorePermissions {
        path: desktop_dir.clone(),
        mode: 0o755,
    };

    let err = remove_system(&settings, &targets, false).unwrap_err();
    assert_eq!(err.code(), "system_launcher_permission_denied");
    assert!(matches!(
        err,
        AppError::Runner(RunnerError::SystemPermissionDenied { ref path })
            if path == &desktop_file.display().to_string()
    ));
    assert!(err.to_string().contains("elevated shell"));
    // The unremoved entry stays tracked so a later elevated removal can still clean it.
    assert!(settings.exported_path().is_file());

    // Restore permissions and verify a retry now cleans everything cleanly.
    fs::set_permissions(&desktop_dir, fs::Permissions::from_mode(0o755)).unwrap();
    let removed =
        remove_system_with_options(&settings, &targets, &ExportOptions::default(), false).unwrap();
    assert!(!removed.removed.is_empty());
    assert!(!desktop_file.exists());
    assert!(!settings.exported_path().exists());
    assert!(RunnersLedger::load(&settings).unwrap().exported.is_empty());
}

#[cfg(unix)]
#[test]
fn uninstall_surfaces_permission_denied_for_unremovable_exported_launcher() {
    let dir = tempfile::tempdir().unwrap();
    let settings = setup_installed_home(dir.path());
    let menu_root = dir.path().join("sys/share");
    let libexec_dir = dir.path().join("sys/libexec/vibevm");
    let cli_dir = dir.path().join("sys/bin");
    let targets = SystemTargets {
        platform: SystemPlatform::Linux,
        root: dir.path().join("user-share"),
        start: vec!["vibe".into(), "app".into(), "start".into(), "-g".into()],
    };
    let options = ExportOptions::default()
        .with_scope(LauncherScope::System)
        .with_system_menu_root(&menu_root)
        .with_system_libexec_dir(&libexec_dir)
        .with_system_cli_dir(&cli_dir);
    export_system_with_options(
        &ExportRequest {
            settings: &settings,
            targets: &targets,
            collection: None,
            project_root: None,
            dry_run: false,
        },
        &options,
    )
    .unwrap();

    fs::set_permissions(&cli_dir, fs::Permissions::from_mode(0o555)).unwrap();
    let _guard = RestorePermissions {
        path: cli_dir.clone(),
        mode: 0o755,
    };

    let proxy_image = dir.path().join("proxy-stub");
    fs::write(&proxy_image, b"stub").unwrap();
    let progress = vibe_core::progress::Progress::default();
    let ctx = OperationContext {
        http_client: None,
        download_headers: None,
        import_scope: None,
        missing_command: None,
        settings: &settings,
        json: false,
        offline: true,
        chooser: None,
        proxy_image: &proxy_image,
        facts: crate::steps::HostFacts::default(),
        feature_chooser: None,
        parameter_prompt: None,
        license_prompt: None,
        on_plan: None,
        on_notice: None,
        progress: &progress,
        quiet_children: true,
        panel: None,
        on_step_log: None,
        interrupt: None,
        agent: crate::agents::AgentHooks::default(),
        resolver: None,
        resolver_scope: crate::operations::ResolverScope::Caller,
        source_reader: None,
        environment: None,
        search_path: None,
        user_config: None,
    };
    let err = uninstall(&ctx, PKG_KEY, &RemoveRequest::default()).unwrap_err();
    assert_eq!(err.code(), "system_launcher_permission_denied");
    assert!(
        err.to_string()
            .contains(&cli_dir.join("demo").display().to_string())
    );
}

#[cfg(unix)]
#[test]
fn storage_move_surfaces_actionable_notice_for_read_only_system_launcher() {
    let dir = tempfile::tempdir().unwrap();
    let settings = SettingsRoot::new(&dir.path().join("home"));
    storage_add(&settings, &dir.path().join("usb"), None).unwrap();
    create_library(&settings.default_library_path(), DEFAULT_LIBRARY).unwrap();
    let app_bin = dir.path().join("usb/apps/demo/a/bin");
    fs::create_dir_all(&app_bin).unwrap();
    let exe = app_bin.join("demo");
    fs::write(&exe, b"#!/bin/sh\necho ok\n").unwrap();
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();

    let mut index = Index::default();
    index
        .installations
        .insert(PKG_KEY.into(), sample_installation("usb", "apps/demo/a"));
    index.set_default("demo", Some(PKG_KEY.into()));
    index
        .save(
            &settings,
            &HomeEvent::new(crate::catalog::EventKind::Updated),
        )
        .unwrap();

    let menu_root = dir.path().join("sys/share");
    let libexec_dir = dir.path().join("sys/libexec/vibevm");
    let cli_dir = dir.path().join("sys/bin");
    let targets = SystemTargets {
        platform: SystemPlatform::Linux,
        root: dir.path().join("user-share"),
        start: vec!["vibe".into()],
    };
    let options = ExportOptions::default()
        .with_scope(LauncherScope::System)
        .with_system_menu_root(&menu_root)
        .with_system_libexec_dir(&libexec_dir)
        .with_system_cli_dir(&cli_dir);
    export_system_with_options(
        &ExportRequest {
            settings: &settings,
            targets: &targets,
            collection: None,
            project_root: None,
            dry_run: false,
        },
        &options,
    )
    .unwrap();

    fs::set_permissions(&libexec_dir, fs::Permissions::from_mode(0o555)).unwrap();
    let _guard = RestorePermissions {
        path: libexec_dir.clone(),
        mode: 0o755,
    };

    let moved = storage_move(&settings, PKG_KEY, DEFAULT_LIBRARY, None).unwrap();
    assert!(moved.new_app_root.join("bin/demo").is_file());
    assert!(
        moved.message.contains("requires elevated refresh"),
        "expected actionable notice in message: {}",
        moved.message
    );
    assert!(moved.message.contains("elevated shell"));
}
