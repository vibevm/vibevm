#![deny(unsafe_code)]
use super::*;
use vibe_wt::{WtEnv, forge::auth, repo_settings::Settings};

fn registered(selector: &str) -> Result<Value> {
    let mut found = projects()?
        .into_iter()
        .filter(local)
        .filter(|v| matches_selector(v, selector));
    let item = found.next().context("missing local registration")?;
    ensure!(found.next().is_none(), "ambiguous registration; use id:");
    Ok(item)
}
fn set_visibility(env: &WtEnv, settings: &Settings, path: &Path, rule: &str) -> Result<()> {
    use vibe_settings::{
        agents::{Writer, save_setting},
        loader::Layer,
    };
    const KEY: &str = "agents.repo.external_worktree_visibility";
    let file = path.join(".vibe/settings.local.toml");
    let writer = if ["VIBE_AGENT_SESSION", "VIBE_AGENT_TOKEN", "VIBE_BOT_ID"]
        .iter()
        .any(|k| std::env::var_os(k).is_some())
    {
        Writer::Script
    } else {
        Writer::LocalCli
    };
    let mut value = Settings::local_visibility(path)?;
    if rule == "inherit" {
        value.remove("external");
    } else {
        value.insert("external".into(), rule.into());
    }
    if value.is_empty() {
        writer.clear(&file, Layer::L3, KEY)?;
    } else {
        save_setting(&file, Layer::L3, writer, KEY, value.into())?;
    }
    settings.retire_external_rule(env, path)?;
    Ok(())
}
fn matching_avatar(item: &Value, link: &str) -> bool {
    let link = link.trim();
    let slug = match link.split_once('/') {
        Some((_, tail)) if tail.contains('/') => tail,
        Some(_) => link,
        None => return false,
    };
    let avatar = &item["forge_avatar"];
    avatar["label"]
        .as_str()
        .or_else(|| item["forge_avatar_label"].as_str())
        .or_else(|| avatar.as_str())
        .is_some_and(|label| label.trim().eq_ignore_ascii_case(slug))
}
fn repository(item: &mut Value, p: &Value) -> Result<Value> {
    let env = WtEnv::from_process();
    let path = PathBuf::from(text(item, "path")?);
    ensure!(path.is_absolute(), "invalid repository path");
    let settings = Settings::for_checkout(&env, &path)?;
    if let Some(rule) = p["external_worktree_visibility"].as_str().or_else(|| {
        (p["upstream"] == "none")
            .then(|| settings.pending_external_rule(&path))
            .flatten()
    }) {
        set_visibility(&env, &settings, &path, rule)?;
    }
    if p["upstream"] == "none" {
        let mut keys = vec![text(item, "id")?, text(item, "path")?];
        if let Some(key) = item["forge_repo"].as_str() {
            keys.push(key.trim());
        }
        let remote_key;
        if item["kind"] == "git" && item["forge_repo"].is_null() {
            let repo = Repo::discover(&path)?;
            let url = |name: &str| repo.git_checked(&path, &["remote", "get-url", name]).ok();
            let origin = url("origin").unwrap_or_default();
            let upstream = url("upstream");
            if let Ok(project) = auth::repository(
                origin.trim(),
                upstream.as_deref().map(str::trim),
                None,
                &env,
            ) {
                remote_key = format!("{}/{}", project.host(), project.slug());
                keys.push(&remote_key);
            }
        }
        let clear = keys.get(2).is_some_and(|link| matching_avatar(item, link))
            && !settings.has_icon_override();
        Settings::unlink_forge(&env, &keys)?;
        let row = item.as_object_mut().context("invalid registration")?;
        row.remove("forge_repo");
        if clear {
            row.remove("forge_avatar");
            row.remove("forge_avatar_label");
            row.remove("forge_avatar_url");
        }
    }
    let settings = Settings::for_checkout(&env, &path)?;
    let mut result = item.clone();
    result["settings"] = json!({"external_worktree_visibility":settings.external_rule(&path),"external_worktrees":if settings.visible(&path,false){"show"}else{"hide"}});
    Ok(result)
}
pub(super) fn run(group: &str, cmd: &str, p: &Value) -> Result<Value> {
    match cmd {
        "list" => {
            return Ok(json!(
                projects()?.into_iter().filter(local).collect::<Vec<_>>()
            ));
        }
        "update" | "delete" => {
            let item = registered(text(p, "project")?)?;
            if cmd == "delete" {
                return removal::unregister(&item, None);
            }
            return catalog(|data| {
                let current = &mut data["projects"][text(&item, "id")?];
                ensure!(*current == item, "registration changed");
                current["name"] = json!(text(p, "name")?);
                Ok(current.clone())
            });
        }
        "show" | "set" => {
            if cmd == "set" {
                ensure!(
                    p.get("upstream").is_some() || p.get("external_worktree_visibility").is_some(),
                    "require --upstream or --external-worktree-visibility"
                );
                ensure!(
                    p["upstream"].is_null() || p["upstream"] == "none",
                    "only none is accepted for --upstream"
                );
                ensure!(
                    matches!(
                        p["external_worktree_visibility"].as_str(),
                        None | Some("show" | "hide" | "inherit")
                    ),
                    "expected show, hide or inherit"
                );
            }
            let item = registered(text(p, "repo")?)?;
            return catalog(|data| {
                let current = &mut data["projects"][text(&item, "id")?];
                ensure!(*current == item, "registration changed");
                repository(current, p)
            });
        }
        _ => {}
    }
    let path = Path::new(text(p, "path")?).canonicalize()?;
    ensure!(path.is_dir(), "not a directory");
    let name = p["name"]
        .as_str()
        .or_else(|| path.file_name()?.to_str())
        .context("missing project name")?;
    let kind = match p["kind"].as_str() {
        Some("folder") => "folder",
        None | Some("git") if Repo::discover(&path).is_ok() => "git",
        None if group == "project" => "folder",
        None | Some("git") => anyhow::bail!("not a repository; use --kind folder"),
        _ => anyhow::bail!("expected git or folder"),
    };
    let item = row(&path, name, kind);
    catalog(|data| {
        let current = &mut data["projects"][text(&item, "id")?];
        ensure!(local(current), "registration belongs to another host");
        *current = item.clone();
        Ok(item)
    })
}
