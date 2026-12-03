//! Completed offline reports and baseline refusals have distinct wire contracts.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-COMMAND");

use std::{fs, path::Path};
use vibe_test_support::UserScratch;

fn put_package(root: &Path, version: &str, section: &str) -> anyhow::Result<()> {
    fs::create_dir_all(root.join("spec"))?;
    fs::write(
        root.join("vibe.toml"),
        format!("[package]\ngroup='org.acme'\nname='auth'\nkind='flow'\nversion='{version}'\n"),
    )?;
    fs::write(
        root.join("spec/D.xml"),
        format!(
            r#"<spec xmlns="https://vibevm.org/spec/1"><title id="root">D</title>{section}</spec>"#
        ),
    )?;
    Ok(())
}

type Snapshot = Vec<(std::path::PathBuf, Option<Vec<u8>>)>;

fn snapshot(dir: &Path) -> anyhow::Result<Snapshot> {
    let mut files = Vec::new();
    for entry in walkdir::WalkDir::new(dir).sort_by_file_name() {
        let entry = entry?;
        let content = entry
            .file_type()
            .is_file()
            .then(|| fs::read(entry.path()))
            .transpose()?;
        files.push((entry.into_path(), content));
    }
    Ok(files)
}

#[test]
fn offline_compat_exit_and_wire() -> anyhow::Result<()> {
    let user = UserScratch::new();
    let cwd = tempfile::tempdir()?;
    let candidate = cwd.path().join("candidate");
    put_package(
        &cwd.path().join("prior"),
        "1.0.0",
        r#"<Plain title="Plain"/>"#,
    )?;
    put_package(&candidate, "1.1.0", "")?;
    let run = |against: &str, json: bool| {
        let mut cmd = user.vibe();
        cmd.env_remove("VIBE_NO_DEFAULT_REGISTRY")
            .current_dir(cwd.path())
            .args([
                "registry",
                "check-compat",
                "--path",
                "candidate",
                "--against",
                against,
            ]);
        if json {
            cmd.arg("--json");
        }
        cmd.assert()
    };
    for (section, class, code, counts) in [
        ("", "removed-without-tombstone", 1, "errors=1 infos=0"),
        (
            r#"<Plain title="Plain"><status stage="impl" state="void"/></Plain>"#,
            "removed-with-tombstone",
            0,
            "errors=0 infos=1",
        ),
    ] {
        if !section.is_empty() {
            put_package(&candidate, "1.1.0", section)?;
            // An explicit path must not consult even a malformed registry declaration.
            fs::write(user.settings.join("registry.toml"), "not toml")?;
        }
        let before = snapshot(cwd.path())?;
        let json = format!(
            concat!(
                r#"{{"protocol":"vibe-anchor-compat/1","candidate":"org.acme/auth@1.1.0","baseline":"org.acme/auth@1.0.0","anchors":["#,
                r#"{{"anchor":"spec://org.acme/auth/D#Plain","classification":"{}"}}]}}"#,
                "\n"
            ),
            class
        );
        let text = format!(
            "spec://org.acme/auth/D#Plain {class}\nanchor-compat: candidate=org.acme/auth@1.1.0 baseline=org.acme/auth@1.0.0 {counts}\n"
        );
        run("prior", true).code(code).stdout(json).stderr("");
        run("prior", false).code(code).stdout(text).stderr("");
        for json in [true, false] {
            run("missing", json)
                .code(1)
                .stdout("")
                .stderr("replay-target-not-found: previous release unavailable\n");
        }
        assert_eq!(snapshot(cwd.path())?, before);
        if section.is_empty() {
            assert!(!user.settings.join("registry.toml").exists());
        } else {
            assert_eq!(fs::read(user.settings.join("registry.toml"))?, b"not toml");
        }
    }
    Ok(())
}
