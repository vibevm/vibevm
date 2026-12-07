use std::collections::BTreeMap;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use vibe_core::manifest::{IconDecl, LauncherDecl, LauncherKind, PublicCommandDecl};
use vibe_exe_runner_kit::macho::MH_MAGIC_64;
use vibe_exe_runner_kit::{
    LauncherMode, LauncherScope, SUBSYSTEM_WINDOWS_CUI, SUBSYSTEM_WINDOWS_GUI, extract_pe_icon,
    inspect_binary, parse_managed_script, read_pe_subsystem, verify_macho_adhoc_structure,
};

#[path = "test_stubs.rs"]
mod test_stubs;

use test_stubs::{sample_png_bytes, synthetic_macho64_stub, synthetic_pe64_stub};

use crate::catalog::{HomeEvent, carry_over};
use crate::desktop::DesktopFile;
use crate::export::{
    ApplicationExported, EXPORTED_PROTOCOL, ExportOptions, ExportRequest, SystemPlatform,
    SystemTargets, export_system_with_options, user_launchers_dir,
};
use crate::index::{
    ApplicationMenu, AuthoredCommands, Index, Installation, Location, Method, PackageCoordinate,
};
use crate::runners::RunnersLedger;
use crate::settings::SettingsRoot;
use crate::storage::{
    DEFAULT_LIBRARY, add as storage_add, create_library, relocate as storage_move,
};

const PKG_KEY: &str = "org.example/demo@1.0.0";
const PKG_KEY_V2: &str = "org.example/demo@2.0.0";

fn demo_launcher(
    id: &str,
    name: &str,
    exe: &str,
    kind: LauncherKind,
    default: bool,
) -> LauncherDecl {
    LauncherDecl {
        id: id.into(),
        name: name.into(),
        executable: exe.into(),
        kind: Some(kind),
        menu: Some(true),
        default,
        ..LauncherDecl::default()
    }
}

fn make_inst(
    version: &str,
    library: &str,
    directory: &str,
    launchers: Vec<LauncherDecl>,
    public_commands: Vec<PublicCommandDecl>,
    menu_group: Option<&str>,
) -> Installation {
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
            version: version.into(),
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
        launchers,
        public_commands,
        path_dirs: vec!["bin".into()],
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
        menu: ApplicationMenu {
            menu_group: menu_group.map(str::to_owned),
            ..Default::default()
        },
        steps: Vec::new(),
        lifecycle: Default::default(),
    }
}

fn save_single(settings: &SettingsRoot, inst: Installation) {
    let key = inst.package.key();
    let mut index = Index::default();
    index.installations.insert(key.clone(), inst);
    index.set_default("demo", Some(key));
    index
        .save(
            settings,
            &HomeEvent::new(crate::catalog::EventKind::Updated),
        )
        .unwrap();
}

fn write_exec(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, bytes).unwrap();
    #[cfg(unix)]
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn run_export(
    settings: &SettingsRoot,
    targets: &SystemTargets,
    opts: &ExportOptions,
) -> ApplicationExported {
    export_system_with_options(
        &ExportRequest {
            settings,
            targets,
            collection: None,
            project_root: None,
            dry_run: false,
        },
        opts,
    )
    .unwrap()
}

#[test]
fn macos_app_export_writes_adhoc_signed_exe_runner_not_shell_script() {
    let dir = tempfile::tempdir().unwrap();
    let settings = SettingsRoot::new(&dir.path().join("home"));
    create_library(&settings.default_library_path(), DEFAULT_LIBRARY).unwrap();
    let app_root = settings.default_library_path().join("apps/demo/v1");
    write_exec(&app_root.join("bin/demo"), b"macho-target-placeholder");
    fs::write(app_root.join("icon.png"), sample_png_bytes()).unwrap();

    let mut launcher = demo_launcher(
        "main",
        "Demo Studio",
        "$app_bin/demo",
        LauncherKind::Gui,
        true,
    );
    launcher.args = vec!["--workspace".into(), "$app_root".into()];
    launcher.working_directory = Some("$app_root".into());
    launcher.env = BTreeMap::from([("DEMO_HOME".into(), "$app_root".into())]);
    launcher.icon = Some(IconDecl::Path("$app_root/icon.png".into()));
    save_single(
        &settings,
        make_inst(
            "1.0.0",
            DEFAULT_LIBRARY,
            "apps/demo/v1",
            vec![launcher],
            vec![],
            None,
        ),
    );

    let apps_dir = dir.path().join("Applications");
    let targets = SystemTargets {
        platform: SystemPlatform::Macos,
        root: apps_dir.clone(),
        start: vec!["vibe".into()],
    };
    let exported = run_export(
        &settings,
        &targets,
        &ExportOptions::default().with_runner_stub(synthetic_macho64_stub()),
    );
    assert_eq!(exported.protocol, EXPORTED_PROTOCOL);
    assert_eq!(exported.entries.len(), 1);

    let bundle = apps_dir.join("Demo Studio.app");
    let exec_path = bundle.join("Contents/MacOS/vibe-launcher");
    let exec_bytes = fs::read(&exec_path).unwrap();
    assert!(!exec_bytes.starts_with(b"#!/bin/sh"));
    assert_eq!(&exec_bytes[0..4], &MH_MAGIC_64.to_le_bytes());
    assert!(verify_macho_adhoc_structure(&exec_bytes).unwrap());

    let inspected = inspect_binary(&exec_bytes).unwrap();
    let canon_root = fs::canonicalize(&app_root).unwrap();
    assert_eq!(
        inspected.spec.target,
        canon_root.join("bin/demo").display().to_string()
    );
    assert_eq!(
        inspected.spec.args,
        vec!["--workspace".to_owned(), canon_root.display().to_string()]
    );
    assert_eq!(
        inspected.spec.env_set.get("DEMO_HOME").map(String::as_str),
        Some(canon_root.display().to_string().as_str())
    );
    assert_eq!(
        inspected.spec.working_directory.as_deref(),
        Some(canon_root.display().to_string().as_str())
    );
    assert_eq!(
        inspected.spec.path_prepend,
        vec![canon_root.join("bin").display().to_string()]
    );
    assert_eq!(
        &fs::read(bundle.join("Contents/Resources/icon.icns")).unwrap()[0..4],
        b"icns"
    );

    let plist = fs::read_to_string(bundle.join("Contents/Info.plist")).unwrap();
    assert!(plist.contains("<key>VibeKey</key>") && plist.contains("<key>VibeHome</key>"));
    assert!(plist.contains("<key>CFBundleIconFile</key>\n  <string>icon.icns</string>"));
    assert!(!bundle.join("Contents/MacOS/start.command").exists());

    let ledger = RunnersLedger::load(&settings).unwrap();
    assert_eq!(ledger.exported.len(), 1);
    assert_eq!(ledger.exported[0].scope, LauncherScope::User);
    assert_eq!(ledger.exported[0].format, LauncherMode::Binary);
    assert_eq!(ledger.exported[0].sha256, inspected.file_sha256);
    assert_eq!(
        ledger.exported[0].binary_path,
        exec_path.display().to_string()
    );
}

#[test]
fn windows_start_menu_export_emits_exe_runner_without_powershell() {
    let dir = tempfile::tempdir().unwrap();
    let settings = SettingsRoot::new(&dir.path().join("home"));
    create_library(&settings.default_library_path(), DEFAULT_LIBRARY).unwrap();
    let app_root = settings.default_library_path().join("apps/demo/v1");
    fs::create_dir_all(app_root.join("bin")).unwrap();
    fs::write(app_root.join("bin/demo-gui.exe"), b"MZ-target").unwrap();
    fs::write(app_root.join("bin/demo-cli.exe"), b"MZ-target").unwrap();
    fs::write(app_root.join("app.png"), sample_png_bytes()).unwrap();

    let mut gui = demo_launcher(
        "gui",
        "Demo GUI",
        "$app_bin/demo-gui.exe",
        LauncherKind::Gui,
        true,
    );
    gui.args = vec!["--open".into()];
    gui.icon = Some(IconDecl::Path("$app_root/app.png".into()));
    let cli = demo_launcher(
        "cli",
        "Demo CLI",
        "$app_bin/demo-cli.exe",
        LauncherKind::Command,
        false,
    );
    save_single(
        &settings,
        make_inst(
            "1.0.0",
            DEFAULT_LIBRARY,
            "apps/demo/v1",
            vec![gui, cli],
            vec![],
            Some("Demo Suite"),
        ),
    );

    let start_menu = dir.path().join("StartMenu/Programs");
    let targets = SystemTargets {
        platform: SystemPlatform::Windows,
        root: start_menu.clone(),
        start: vec!["vibe.exe".into()],
    };
    run_export(
        &settings,
        &targets,
        &ExportOptions::default().with_runner_stub(synthetic_pe64_stub()),
    );

    let gui_exe = start_menu.join("Demo Suite/Demo GUI.exe");
    let cli_exe = start_menu.join("Demo Suite/Demo CLI.exe");
    assert!(gui_exe.is_file() && cli_exe.is_file());
    assert!(!start_menu.join("Demo Suite/Demo GUI.lnk").exists());

    let gui_bytes = fs::read(&gui_exe).unwrap();
    let cli_bytes = fs::read(&cli_exe).unwrap();
    assert_eq!(
        read_pe_subsystem(&gui_bytes).unwrap(),
        Some(SUBSYSTEM_WINDOWS_GUI)
    );
    assert_eq!(
        read_pe_subsystem(&cli_bytes).unwrap(),
        Some(SUBSYSTEM_WINDOWS_CUI)
    );
    assert!(
        extract_pe_icon(&gui_bytes)
            .unwrap()
            .is_some_and(|b| !b.frames.is_empty())
    );

    let inspected = inspect_binary(&gui_bytes).unwrap();
    assert!(inspected.spec.gui && inspected.spec.target.ends_with("demo-gui.exe"));
    assert_eq!(inspected.spec.args, vec!["--open".to_owned()]);
}

#[test]
fn script_mode_emits_lossless_managed_scripts_on_macos_and_windows() {
    let dir = tempfile::tempdir().unwrap();
    let settings = SettingsRoot::new(&dir.path().join("home"));
    create_library(&settings.default_library_path(), DEFAULT_LIBRARY).unwrap();
    write_exec(
        &settings
            .default_library_path()
            .join("apps/demo/v1/bin/demo"),
        b"#!/bin/sh\n",
    );

    let mut launcher = demo_launcher("main", "Demo", "$app_bin/demo", LauncherKind::Gui, true);
    launcher.args = vec!["--flag".into()];
    save_single(
        &settings,
        make_inst(
            "1.0.0",
            DEFAULT_LIBRARY,
            "apps/demo/v1",
            vec![launcher],
            vec![],
            None,
        ),
    );
    let script_opts = ExportOptions::default().with_mode(LauncherMode::Script);

    let mac_root = dir.path().join("MacApps");
    run_export(
        &settings,
        &SystemTargets {
            platform: SystemPlatform::Macos,
            root: mac_root.clone(),
            start: vec!["vibe".into()],
        },
        &script_opts,
    );
    let mac_script =
        fs::read_to_string(mac_root.join("Demo.app/Contents/MacOS/vibe-launcher")).unwrap();
    assert_eq!(
        parse_managed_script(&mac_script).unwrap().unwrap().args,
        vec!["--flag".to_owned()]
    );

    let win_root = dir.path().join("WinMenu");
    run_export(
        &settings,
        &SystemTargets {
            platform: SystemPlatform::Windows,
            root: win_root.clone(),
            start: vec!["vibe.exe".into()],
        },
        &script_opts,
    );
    let win_script = fs::read_to_string(win_root.join("Demo.cmd")).unwrap();
    assert_eq!(
        parse_managed_script(&win_script).unwrap().unwrap().args,
        vec!["--flag".to_owned()]
    );
}

#[test]
fn linux_user_and_system_export_emit_direct_exe_runner_and_cli_commands() {
    let dir = tempfile::tempdir().unwrap();
    let settings = SettingsRoot::new(&dir.path().join("home"));
    create_library(&settings.default_library_path(), DEFAULT_LIBRARY).unwrap();
    write_exec(
        &settings
            .default_library_path()
            .join("apps/demo/v1/bin/demo"),
        b"#!/bin/sh\necho hi\n",
    );

    let launcher = demo_launcher("main", "Demo", "$app_bin/demo", LauncherKind::Gui, true);
    let cmd = PublicCommandDecl {
        name: "demo".into(),
        launcher: "main".into(),
    };
    save_single(
        &settings,
        make_inst(
            "1.0.0",
            DEFAULT_LIBRARY,
            "apps/demo/v1",
            vec![launcher],
            vec![cmd],
            None,
        ),
    );

    let user_share = dir.path().join("user/share");
    let targets = SystemTargets {
        platform: SystemPlatform::Linux,
        root: user_share.clone(),
        start: vec!["vibe".into()],
    };
    run_export(&settings, &targets, &ExportOptions::default());
    let user_runner = user_launchers_dir(&settings).join("org.example-demo-main");
    let user_desktop = DesktopFile::parse(
        &fs::read_to_string(user_share.join("applications/vibe-org.example-demo-main.desktop"))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        user_desktop.string(DesktopFile::MAIN, "Exec").as_deref(),
        Some(user_runner.display().to_string().as_str())
    );
    assert_eq!(
        inspect_binary(&fs::read(&user_runner).unwrap())
            .unwrap()
            .spec
            .scope,
        LauncherScope::User
    );

    let (sys_share, sys_bin) = (dir.path().join("sys/share"), dir.path().join("sys/bin"));
    let sys_opts = ExportOptions::default()
        .with_scope(LauncherScope::System)
        .with_system_menu_root(&sys_share)
        .with_system_cli_dir(&sys_bin);
    run_export(&settings, &targets, &sys_opts);
    let sys_runner = dir.path().join("sys/libexec/vibevm/org.example-demo-main");
    let sys_cli = sys_bin.join("demo");
    assert!(sys_runner.is_file() && sys_cli.is_file());
    let sys_desktop = DesktopFile::parse(
        &fs::read_to_string(sys_share.join("applications/vibe-org.example-demo-main.desktop"))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        sys_desktop.string(DesktopFile::MAIN, "Exec").as_deref(),
        Some(sys_runner.display().to_string().as_str())
    );
    let cli_inspected = inspect_binary(&fs::read(&sys_cli).unwrap()).unwrap();
    assert_eq!(cli_inspected.spec.scope, LauncherScope::System);
    assert!(!cli_inspected.spec.gui);

    let ledger = RunnersLedger::load(&settings).unwrap();
    assert_eq!(ledger.exported.len(), 1);
    assert_eq!(ledger.exported[0].scope, LauncherScope::System);
    assert_eq!(
        ledger.exported[0].cli_paths,
        vec![sys_cli.display().to_string()]
    );
}

#[test]
fn storage_move_refreshes_exported_direct_exe_runner_target() {
    let dir = tempfile::tempdir().unwrap();
    let settings = SettingsRoot::new(&dir.path().join("home"));
    storage_add(&settings, &dir.path().join("usb"), None).unwrap();
    create_library(&settings.default_library_path(), DEFAULT_LIBRARY).unwrap();
    write_exec(
        &dir.path().join("usb/apps/demo/v1/bin/demo"),
        b"#!/bin/sh\necho ok\n",
    );

    let mut launcher = demo_launcher("main", "Demo", "$app_bin/demo", LauncherKind::Gui, true);
    launcher.working_directory = Some("$app_root".into());
    let mut inst = make_inst("1.0.0", "usb", "apps/demo/v1", vec![launcher], vec![], None);
    inst.path_dirs.clear();
    save_single(&settings, inst);

    let targets = SystemTargets {
        platform: SystemPlatform::Linux,
        root: dir.path().join("share"),
        start: vec!["vibe".into()],
    };
    run_export(&settings, &targets, &ExportOptions::default());

    let runner_path = user_launchers_dir(&settings).join("org.example-demo-main");
    let before = inspect_binary(&fs::read(&runner_path).unwrap()).unwrap();
    assert!(before.spec.target.contains("usb"));

    let moved = storage_move(&settings, PKG_KEY, DEFAULT_LIBRARY, None).unwrap();
    let after = inspect_binary(&fs::read(&runner_path).unwrap()).unwrap();
    let new_canon = fs::canonicalize(&moved.new_app_root).unwrap();
    assert_eq!(
        after.spec.target,
        new_canon.join("bin/demo").display().to_string()
    );
    assert_eq!(
        after.spec.working_directory.as_deref(),
        Some(new_canon.display().to_string().as_str())
    );
    assert_ne!(after.file_sha256, before.file_sha256);

    let ledger = RunnersLedger::load(&settings).unwrap();
    assert_eq!(ledger.exported[0].sha256, after.file_sha256);
    assert_eq!(ledger.exported[0].spec.target, after.spec.target);
}

#[test]
fn carry_over_refreshes_exported_direct_exe_runner_target() {
    let dir = tempfile::tempdir().unwrap();
    let settings = SettingsRoot::new(&dir.path().join("home"));
    create_library(&settings.default_library_path(), DEFAULT_LIBRARY).unwrap();
    let v1_root = settings.default_library_path().join("apps/demo/v1");
    let v2_root = settings.default_library_path().join("apps/demo/v2");
    write_exec(&v1_root.join("bin/demo"), b"#!/bin/sh\necho v1\n");
    write_exec(&v2_root.join("bin/demo"), b"#!/bin/sh\necho v2\n");

    let launcher = demo_launcher("main", "Demo", "$app_bin/demo", LauncherKind::Gui, true);
    let inst_v1 = make_inst(
        "1.0.0",
        DEFAULT_LIBRARY,
        "apps/demo/v1",
        vec![launcher.clone()],
        vec![],
        None,
    );
    let inst_v2 = make_inst(
        "2.0.0",
        DEFAULT_LIBRARY,
        "apps/demo/v2",
        vec![launcher],
        vec![],
        None,
    );
    save_single(&settings, inst_v1.clone());

    let targets = SystemTargets {
        platform: SystemPlatform::Linux,
        root: dir.path().join("share"),
        start: vec!["vibe".into()],
    };
    run_export(&settings, &targets, &ExportOptions::default());

    let _lock = settings.lock().unwrap();
    carry_over(&settings, &inst_v1, &inst_v2).unwrap();

    let runner_path = user_launchers_dir(&settings).join("org.example-demo-main");
    let refreshed = inspect_binary(&fs::read(&runner_path).unwrap()).unwrap();
    let canon_v2 = fs::canonicalize(&v2_root).unwrap();
    assert_eq!(
        refreshed.spec.target,
        canon_v2.join("bin/demo").display().to_string()
    );
    assert_eq!(
        refreshed.spec.launcher_key.as_deref(),
        Some("org.example/demo@2.0.0#main")
    );

    let ledger = RunnersLedger::load(&settings).unwrap();
    assert_eq!(ledger.exported[0].installation_key, PKG_KEY_V2);
    assert_eq!(ledger.exported[0].sha256, refreshed.file_sha256);
}
