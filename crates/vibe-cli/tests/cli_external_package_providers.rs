//! Real provider RPC, application payload, public shim and removal contract.
use std::{
    path::Path,
    process::{Command, Output},
};
use tempfile::tempdir;
fn cmd(root: &Path, bin: &str, args: &[&str]) -> Output {
    let settings = root.join("settings");
    let mut paths = vec![settings.join("opt/bin")];
    paths.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
    Command::new(bin)
        .args(args)
        .current_dir(root)
        .env("HOME", root)
        .env("USERPROFILE", root)
        .env("VIBE_SETTINGS", settings)
        .env("PATH", std::env::join_paths(paths).unwrap())
        .output()
        .unwrap()
}
fn good(out: Output) -> String {
    let s = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{s}");
    s
}
#[test]
fn mini_steam_lifecycle() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let v = |a: &[&str]| cmd(root, env!("CARGO_BIN_EXE_vibe"), a);
    let demo = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../campaigns/repo-packages-and-providers-2026-12/demo/mini-steam-pkg/package")
        .canonicalize()
        .unwrap();
    good(v(&[
        "pkg",
        "pack",
        demo.to_str().unwrap(),
        "--output",
        "mini.vibepkg",
    ]));
    good(v(&["install", "-g", "mini.vibepkg", "--yes"]));
    let registry = root.join("settings/registry.toml");
    assert!(
        std::fs::read_to_string(&registry)
            .unwrap()
            .contains("provider")
    );
    assert!(good(v(&["search", "snake", "--json"])).contains("io.arcade.steam"));
    let second = root.join("second");
    std::fs::create_dir(&second).unwrap();
    let manifest = std::fs::read_to_string(demo.join("vibe.toml"))
        .unwrap()
        .replace("name = \"mini-steam\"", "name = \"second-steam\"")
        .replace("id = \"steam\"", "id = \"second\"")
        .replace("io.arcade.steam", "io.arcade.second")
        .replace("mini-steam-provider", "second-provider");
    std::fs::write(second.join("vibe.toml"), manifest).unwrap();
    std::fs::copy(demo.join("payload.tar.gz"), second.join("payload.tar.gz")).unwrap();
    good(v(&["pkg", "pack", "second", "--output", "second.vibepkg"]));
    good(v(&["install", "-g", "second.vibepkg", "--yes"]));
    let collision = v(&["install", "-g", "snake@=1.0.0"]);
    assert_eq!(collision.status.code(), Some(7));
    let err = String::from_utf8_lossy(&collision.stderr);
    assert!(err.contains("steam:snake") && err.contains("second:snake"));
    assert!(good(v(&["search", "snake", "--json"])).contains("io.arcade.second"));
    // Substitute an observable Python lookup only during the offline search. No provider may run it.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let fake = root.join("python3");
        std::fs::write(&fake, "#!/bin/sh\ntouch \"$0.spawned\"\nexit 1\n").unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let o = Command::new(env!("CARGO_BIN_EXE_vibe"))
            .args(["--offline", "search", "--registry", "steam", "snake"])
            .current_dir(root)
            .env("HOME", root)
            .env("VIBE_SETTINGS", root.join("settings"))
            .env(
                "PATH",
                std::env::join_paths(
                    std::iter::once(root.to_path_buf())
                        .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
                )
                .unwrap(),
            )
            .output()
            .unwrap();
        good(o);
        assert!(!root.join("python3.spawned").exists());
    }
    good(v(&["uninstall", "-g", "org.arcade/second-steam", "--yes"]));
    good(v(&["install", "-g", "snake@=1.0.0", "--yes"]));
    good(cmd(root, "snake", &["--self-test"]));
    good(v(&["app", "run", "-g", "snake", "--", "--self-test"]));
    assert!(good(v(&["app", "versions", "-g", "snake"])).contains("1.1.0"));
    assert!(good(v(&["outdated", "-g"])).contains("1.1.0"));
    good(v(&[
        "update",
        "-g",
        "snake",
        "--registry",
        "steam",
        "--yes",
    ]));
    assert!(good(cmd(root, "snake", &["--version"])).contains("1.1.0"));
    assert!(
        !v(&["uninstall", "-g", "org.arcade/mini-steam"])
            .status
            .success()
    );
    good(v(&["uninstall", "-g", "snake", "--yes"]));
    good(v(&["install", "-g", "steam:snake", "--yes"]));
    good(v(&[
        "uninstall",
        "-g",
        "org.arcade/mini-steam",
        "--cascade",
        "--yes",
    ]));
    assert!(
        !std::fs::read_to_string(registry)
            .unwrap()
            .contains("type = \"provider\"")
    );
}
