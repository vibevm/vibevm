//! Observe three global owners without creating a personal project.
use super::*;
use serde_json::json;
pub(super) fn run(ctx: &output::Context, args: &ListArgs) -> Result<()> {
    let settings = crate::commands::app::global::settings_root()?;
    let project = vibe_core::user_project::admit_root(Some(settings.path().into()))
        .map_err(|e| anyhow!("{e}"))?;
    let kind = args
        .kind
        .as_deref()
        .map(PackageKind::from_str)
        .transpose()?;
    let mut rows = Vec::new();
    match vibe_workspace::user_project::status(&project) {
        vibe_workspace::user_project::Observation::Initialized { .. } => {
            for p in load_lockfile(&project)?.packages {
                if kind.is_none_or(|k| k == p.kind) {
                    rows.push(serde_json::to_value(p)?);
                }
            }
        }
        vibe_workspace::user_project::Observation::Unavailable(e) => bail!("{e}"),
        _ => {}
    }
    if kind.is_none_or(|k| k == PackageKind::Repo) {
        for r in vibe_registry::repo_packages::list_installed_repo_packages(settings.path())? {
            rows.push(json!({"kind":"repo","group":r.group,"name":r.name,"version":r.version,"content_hash":r.content_hash}));
        }
    }
    if kind.is_none_or(|k| k == PackageKind::App) {
        let listing = serde_json::to_value(vibe_app::list(&settings)?)?;
        for a in listing["installations"].as_array().into_iter().flatten() {
            let Some((coord, version)) = a["key"].as_str().and_then(|k| k.rsplit_once('@')) else {
                continue;
            };
            let Some((group, name)) = coord.split_once('/') else {
                continue;
            };
            rows.push(json!({"kind":"app","group":group,"name":name,"version":version}));
        }
    }
    if ctx.is_json() {
        ctx.emit_json(&json!({"ok":true,"command":"list","project":project,"count":rows.len(),"packages":rows}))
    } else {
        for r in rows {
            ctx.summary(&format!(
                "{} {}/{}@{}",
                r["kind"].as_str().unwrap_or(""),
                r["group"].as_str().unwrap_or(""),
                r["name"].as_str().unwrap_or(""),
                r["version"].as_str().unwrap_or("")
            ));
        }
        Ok(())
    }
}
