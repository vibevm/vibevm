//! Host aliases share a store and report the revision that was actually projected.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-INTEGRATION");
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use vibe_wt::family::FamilyDocument;

fn invoke(repo: &Path, home: &Path, binary: &str, args: &[&str]) -> Result<Output> {
    Ok(Command::new(binary)
        .current_dir(repo)
        .args(args)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("VIBE_SETTINGS", home.join("settings"))
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("XDG_RUNTIME_DIR", home.join("runtime"))
        .env("JSONSLUG_RUNTIME_DIR", home.join("runtime"))
        .env("JSONSLUG_MODE", "direct")
        .env("VWT_CONFIG_PATH", home.join("missing-config"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", home.join("gitconfig"))
        .output()?)
}
fn success(out: Output) -> Result<Vec<u8>> {
    ensure!(
        out.status.success(),
        "{} {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(out.stdout)
}
#[test]
fn host_syncdb_first_command_and_idempotent_alias() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    let repo = home.join("repo");
    fs::create_dir(&repo)?;
    fs::create_dir(home.join("runtime"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(home.join("runtime"), fs::Permissions::from_mode(0o700))?;
    }
    let git = |args: &[&str]| success(invoke(&repo, home, "git", args)?);
    let vibe = |args: &[&str]| invoke(&repo, home, env!("CARGO_BIN_EXE_vibe"), args);
    git(&["init", "-qb", "main"])?;
    git(&[
        "-c",
        "user.name=Fixture",
        "-c",
        "user.email=test@example.invalid",
        "commit",
        "--allow-empty",
        "-qm",
        "base",
    ])?;
    let vwt = repo.join(".git/vwt");
    for args in [
        &["wt", "--help"][..],
        &["wt", "--version"],
        &["wt", "syncdb", "--help"],
    ] {
        let out = vibe(args)?;
        // Unlike the standalone binary, some host parsers only accept --version at root.
        if args == ["wt", "--version"] && !out.status.success() {
            assert_eq!(out.status.code(), Some(2));
            assert!(String::from_utf8_lossy(&out.stderr).contains("--version"));
        } else {
            success(out)?;
        }
        assert!(!vwt.exists(), "{args:?} created family state");
    }
    success(vibe(&["wt", "switch", "-c", "feat/host-first"])?)?;
    let store = vwt.join("family-store");
    let db = store.join("family.db");
    let shadow = || -> Result<FamilyDocument> {
        let mut doc: Value = serde_json::from_slice(&fs::read(store.join("family.json"))?)?;
        doc.as_object_mut()
            .context("projected document")?
            .remove("_projection");
        Ok(serde_json::from_value(doc)?)
    };
    let family = shadow()?;
    assert!(db.is_file());
    assert_eq!(family.nodes.len(), 2);
    assert_eq!(family.nodes["wt0"].branch.as_deref(), Some("main"));
    assert_eq!(
        family.nodes["wt1"].branch.as_deref(),
        Some("feat/host-first")
    );
    git(&["worktree", "add", "-qb", "external", "../external"])?;
    let mut revision = None;
    for (alias, changed) in [("wt", true), ("worktree", false)] {
        let output: Value = serde_json::from_slice(&success(vibe(&[alias, "syncdb", "--json"])?)?)?;
        assert_eq!(output["ok"], true, "{output}");
        assert_eq!(output["changed"], changed, "{output}");
        assert_eq!(output["nodes"], 3, "{output}");
        let store = jsonslug::Store::open_existing(&db)?.context("missing committed DB")?;
        let rev = output["projection_revision"]
            .as_u64()
            .context("missing projection revision")?;
        assert_eq!(store.projection_revision()?, Some(rev));
        let (current, value) = store.snapshot()?;
        assert_eq!(rev, current);
        assert_eq!(serde_json::from_value::<FamilyDocument>(value)?, shadow()?);
        if let Some(first) = revision {
            assert_eq!(rev, first);
        }
        revision = Some(rev);
    }
    Ok(())
}
