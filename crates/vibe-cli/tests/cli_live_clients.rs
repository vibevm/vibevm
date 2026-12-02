//! Opt-in local client checks, never part of CI. Run with
//! `cargo test -p vibe-cli --test cli_live_clients -- --ignored live_deploy_ --nocapture`.
//! Qwen uses a separate skill-only lane: `--ignored --exact live_skill_install_qwen`.
//! Expected for the versions this fixture targets: Claude passes; Codex 0.167.x and
//! OpenCode 2.2.x are outside the provider's 0.148.x and 1.17.x pins. OpenCode's
//! node launcher also needs PATH, which the provider does not forward.

#[path = "cli_live_clients/harness.rs"]
mod harness;

use harness::{
    Client, IsolatedHome, Located, RealHomeSentinel, claude_lists, codex_lists, locate, summary,
    version_token,
};
use std::{fs, path::Path};
use vibe_test_support::UserScratch;

const FOREIGN: &str = "foreign neighbour\n";
const LIVE_SKILL: &str = "---\nname: live-skill\ndescription: Live check skill.\n---\n\nBody.\n";
fn deploy_project(root: &Path, client: Client) {
    for (name, body) in [
        ("skills/live-skill/SKILL.md", LIVE_SKILL),
        (
            "plugin/plugin.json",
            "{\n  \"name\": \"live-plugin\",\n  \"version\": \"0.1.0\",\n  \"description\": \"Live check plugin.\"\n}\n",
        ),
        (
            "plugin/skills/live-plugin-skill/SKILL.md",
            "---\nname: live-plugin-skill\ndescription: Live check plugin skill.\n---\n\nBody.\n",
        ),
    ] {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }
    fs::write(
        root.join("vibe.toml"),
        r#"[project]
name = "live-clients"
version = "0.1.0"

[[artifacts.package]]
id = "live-skill"
mechanism = "package:static-skill"
outputs = [{ id = "live-skill.md", kind = "skill" }]
config = { source = "skills/live-skill" }

[[artifacts.package]]
id = "live-plugin"
mechanism = "package:agent-plugin"
inputs = []
outputs = [{ id = "live-plugin.dir", kind = "agent-plugin" }]
config = { source = "plugin" }

[[artifacts.package]]
id = "p-{client}"
mechanism = "package:{client}-plugin"
inputs = [{ artifact = "live-plugin.dir" }]
outputs = [{ id = "p-{client}.dir", kind = "directory" }]
config = { components = ["skills"] }

[[deploy.target]]
id = "{client}-skill"
artifact = "live-skill.md"
mechanism = "deploy:{client}-skill"
config = { name = "live-skill" }

[[deploy.target]]
id = "{client}-plugin"
artifact = "p-{client}.dir"
mechanism = "deploy:{client}-plugin"
config = { name = "live-plugin" }

[deploy.profiles.live]
targets = ["{client}-skill", "{client}-plugin"]
"#
        .replace("{client}", client.word()),
    )
    .unwrap();
}

fn plant_foreign(home: &Path, client: Client) {
    let foreign = home.join(client.skills_relative()).join("foreign-skill");
    fs::create_dir_all(&foreign).unwrap();
    fs::write(foreign.join("SKILL.md"), FOREIGN).unwrap();
}

fn skill_project(root: &Path) {
    let source = root.join("skills/live-skill");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("SKILL.md"), LIVE_SKILL).unwrap();
    fs::write(
        root.join("vibe.toml"),
        r#"[package]
group = "org.example"
name = "live-clients"
kind = "tool"
version = "0.1.0"
authors = ["Fixture"]
license = "UPL-1.0"
description = "live client check fixture"
keywords = ["fixture"]

[[skill]]
name = "live-skill"
path = "skills/live-skill"
description = "Live check skill"
include = ["SKILL.md"]
"#,
    )
    .unwrap();
}

fn run_skill_lane(client: Client) {
    let word = client.word();
    let bin = match locate(client) {
        Located::Skip(reason) => {
            eprintln!("SKIP {word}: {reason}");
            return;
        }
        Located::Found(bin) => bin,
    };
    let sentinel = RealHomeSentinel::capture();
    let home = IsolatedHome::new();
    let user = UserScratch::new();
    let project = tempfile::tempdir().unwrap();
    skill_project(project.path());
    plant_foreign(home.path(), client);
    let version = home
        .client_command(client, &bin)
        .arg("--version")
        .output()
        .map(|out| version_token(&String::from_utf8_lossy(&out.stdout)))
        .unwrap_or_else(|_| "unknown".into());
    let skills = home.path().join(client.skills_relative());
    let target = skills.join("live-skill");
    let run = |verb: &str, status: &str, projected: &dyn Fn() -> bool| match home
        .vibe_command(&user, bin.parent().unwrap())
        .args([
            "--json", "skill", verb, "--agent", word, "--scope", "user", "--yes", "--path",
        ])
        .arg(project.path())
        .output()
    {
        Ok(out) => {
            let ok = out.status.success()
                && serde_json::from_slice::<serde_json::Value>(&out.stdout)
                    .is_ok_and(|doc| doc["results"][0]["status"] == status)
                && projected();
            if !ok {
                eprintln!(
                    "skill {verb}: {}\n{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                );
            }
            ok
        }
        Err(e) => {
            eprintln!("skill {verb}: {e}");
            false
        }
    };
    let (deploy, undeploy) = if run("install", "created", &|| target.join("SKILL.md").is_file()) {
        let removed = run("uninstall", "removed", &|| {
            fs::symlink_metadata(&target).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
                && fs::read(skills.join("foreign-skill/SKILL.md"))
                    .is_ok_and(|bytes| bytes == FOREIGN.as_bytes())
        });
        ("ok", if removed { "ok" } else { "fail" })
    } else {
        ("fail", "not-run")
    };
    let line = summary(word, &version, deploy, "unverifiable", undeploy);
    println!("{line}");
    sentinel.assert_unchanged();
    assert!(deploy == "ok" && undeploy == "ok", "{line}");
}

#[test]
#[ignore = "live: needs the real client binary — cargo test -p vibe-cli --test cli_live_clients -- --ignored --nocapture"]
fn live_skill_install_qwen() {
    run_skill_lane(Client::Qwen);
}

fn listing(home: &IsolatedHome, client: Client, bin: &Path) -> Option<bool> {
    let parser = match client {
        Client::Claude => claude_lists,
        Client::Codex => codex_lists,
        Client::OpenCode => return None,
        Client::Qwen => unreachable!("qwen has no deploy lane; see run_skill_lane"),
    };
    let output = home
        .client_command(client, bin)
        .args(["plugin", "list", "--json"])
        .output()
        .ok()?;
    if !output.status.success() {
        eprintln!("{}", String::from_utf8_lossy(&output.stderr));
        return None;
    }
    let doc: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    match client {
        Client::Claude => doc.as_array()?,
        Client::Codex => doc["installed"].as_array()?,
        Client::OpenCode => return None,
        Client::Qwen => unreachable!("qwen has no deploy lane; see run_skill_lane"),
    };
    Some(parser(
        &String::from_utf8_lossy(&output.stdout),
        "live-plugin",
    ))
}

fn run_deploy_lane(client: Client) {
    let word = client.word();
    let bin = match locate(client) {
        Located::Skip(reason) => {
            eprintln!("SKIP {word}: {reason}");
            return;
        }
        Located::Found(bin) => bin,
    };
    let sentinel = RealHomeSentinel::capture();
    let home = IsolatedHome::new();
    let user = UserScratch::new();
    let project = tempfile::tempdir().unwrap();
    deploy_project(project.path(), client);
    plant_foreign(home.path(), client);
    let version = home
        .client_command(client, &bin)
        .arg("--version")
        .output()
        .map(|o| version_token(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_else(|_| "unknown".into());
    let command = |args: &[&str]| {
        let output = home
            .vibe_command(&user, bin.parent().unwrap())
            .args(args)
            .arg("--path")
            .arg(project.path())
            .output();
        match output {
            Ok(o) if o.status.success() => true,
            Ok(o) => {
                eprintln!("{}", String::from_utf8_lossy(&o.stderr));
                false
            }
            Err(e) => {
                eprintln!("vibe {args:?}: {e}");
                false
            }
        }
    };
    let (deploy, listed, undeploy) = if command(&["deploy", "--profile", "live", "--offline"]) {
        let status = |found, expected| match found {
            Some(actual) => {
                if actual == expected {
                    "ok"
                } else {
                    "fail"
                }
            }
            None => match client {
                Client::OpenCode => "unverifiable",
                Client::Claude | Client::Codex => "fail",
                Client::Qwen => unreachable!("qwen has no deploy lane; see run_skill_lane"),
            },
        };
        let listed = status(listing(&home, client, &bin), true);
        let root = home.path().join(client.skills_relative());
        let removed = command(&["undeploy", "--profile", "live"])
            && status(listing(&home, client, &bin), false) != "fail"
            && fs::symlink_metadata(root.join("live-skill"))
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            && fs::read(root.join("foreign-skill/SKILL.md"))
                .is_ok_and(|bytes| bytes == FOREIGN.as_bytes());
        ("ok", listed, if removed { "ok" } else { "fail" })
    } else {
        ("fail", "not-run", "not-run")
    };
    let line = summary(word, &version, deploy, listed, undeploy);
    println!("{line}");
    sentinel.assert_unchanged();
    assert!(
        deploy == "ok" && matches!(listed, "ok" | "unverifiable") && undeploy == "ok",
        "{line}"
    );
}

#[test]
#[ignore = "live: needs the real client binary — cargo test -p vibe-cli --test cli_live_clients -- --ignored --nocapture"]
fn live_deploy_claude() {
    run_deploy_lane(Client::Claude);
}

#[test]
#[ignore = "live: needs the real client binary — cargo test -p vibe-cli --test cli_live_clients -- --ignored --nocapture"]
fn live_deploy_codex() {
    run_deploy_lane(Client::Codex);
}

#[test]
#[ignore = "live: needs the real client binary — cargo test -p vibe-cli --test cli_live_clients -- --ignored --nocapture"]
fn live_deploy_opencode() {
    run_deploy_lane(Client::OpenCode);
}

#[test]
#[ignore = "live: needs the real client binary — cargo test -p vibe-cli --test cli_live_clients -- --ignored --nocapture"]
fn live_harness_reads_versions_and_listings() {
    assert_eq!(version_token("2.1.330 (Claude Code)\n"), "2.1.330");
    assert_eq!(version_token("codex-cli 0.167.0\n"), "0.167.0");
    assert_eq!(version_token("opencode v2.2.7\n"), "2.2.7");
    assert_eq!(version_token("no digits\n"), "unknown");
    assert!(claude_lists(
        r#"[{"id":"live-plugin@vibevm-0fc6","scope":"user"}]"#,
        "live-plugin"
    ));
    assert!(!claude_lists("[]", "live-plugin"));
    assert!(codex_lists(
        r#"{"installed":[{"pluginId":"live-plugin@vibevm-1"}],"available":[]}"#,
        "live-plugin"
    ));
    assert!(!codex_lists(
        r#"{"installed":[],"available":[{"name":"live-plugin"}]}"#,
        "live-plugin"
    ));
    assert_eq!(
        summary("claude", "2.1.330", "ok", "ok", "ok"),
        "LIVE claude 2.1.330 deploy=ok listed=ok undeploy=ok"
    );
}
