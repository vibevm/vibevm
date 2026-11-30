//! Offline Spot inventory: never construct a transport, read a session, or probe a registry.
use super::{
    form::default_body,
    registry::{BodyCtx, PageBody, PageDecl},
};
use std::path::Path;
use vibe_registry::spot::{
    accounts::{AccountManager, PLAINTEXT_CACHE_NOTICE},
    manager::list_spot_repos,
    peers::CachedHead,
};
pub(super) fn body(decl: &PageDecl, ctx: &BodyCtx<'_>) -> PageBody {
    let mut b = default_body(decl, ctx);
    b.form.description = vibe_core::settings::settings_dir()
        .map(|p| inventory(&decl.id, &p))
        .unwrap_or_else(|| "Settings directory unavailable".into());
    b
}
fn visible(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(120).collect()
}
fn inventory(id: &str, root: &Path) -> String {
    let m = AccountManager::from_settings_dir(root);
    let mut lines = Vec::new();
    let accounts = if m.layout().accounts_file().is_file() {
        match m.list_accounts() {
            Ok(a) => a,
            Err(_) => return "Cannot read local Telegram account inventory".into(),
        }
    } else {
        Vec::new()
    };
    if id.ends_with(".accounts") {
        for a in accounts {
            lines.push(format!(
                "{}{} · {} · session={} · {} cache bytes",
                visible(&a.alias),
                if a.is_default { " (default)" } else { "" },
                visible(&a.display_name),
                if a.session_present {
                    "present"
                } else {
                    "missing"
                },
                a.cache_bytes
            ));
        }
        lines.push(PLAINTEXT_CACHE_NOTICE.into());
        lines.push("vibe tg login | vibe tg list".into());
    } else {
        let Ok(repos) = list_spot_repos(&root.join("registry.toml")) else {
            return "Cannot read local registry configuration".into();
        };
        for r in repos {
            let name = visible(&r.name);
            let account = r.account.as_deref().unwrap_or("default");
            if id.ends_with(".repositories") {
                let scheme = r
                    .registry
                    .url
                    .as_deref()
                    .and_then(|s| s.split_once("://"))
                    .map(|(s, _)| s)
                    .filter(|s| matches!(*s, "spot" | "spot-ref" | "https" | "tg"))
                    .unwrap_or("other");
                lines.push(format!(
                    "{name} · enabled={} depth={} account={} repo={} supported={} scheme={scheme}",
                    r.enabled,
                    r.depth.unwrap_or(20),
                    visible(account),
                    visible(r.repo_id.as_deref().unwrap_or("unknown")),
                    r.route_supported
                ));
            } else {
                let mut newest = None;
                if let Some(a) = accounts.iter().find(|a| {
                    if account == "default" {
                        a.is_default
                    } else {
                        a.alias == account || a.account_id == account
                    }
                }) && let Some(repo) = r.repo_id.as_deref()
                    && let Ok(dir) = m.layout().account_cache_dir(&a.account_id)
                    && let Ok(children) = std::fs::read_dir(dir)
                {
                    for child in children.flatten() {
                        if !child.file_type().is_ok_and(|t| t.is_dir()) {
                            continue;
                        }
                        let p = child.path().join(if r.key_ref.is_some() {
                            "head.json"
                        } else {
                            "plain-head.json"
                        });
                        let Ok(meta) = std::fs::symlink_metadata(&p) else {
                            continue;
                        };
                        if !meta.is_file() || meta.len() > 8 * 1024 * 1024 {
                            continue;
                        }
                        if let Ok(head) = std::fs::read(p).and_then(|b| {
                            serde_json::from_slice::<CachedHead>(&b).map_err(std::io::Error::other)
                        }) && head.snapshot.validate(Some(repo)).is_ok()
                        {
                            let item = (head.snapshot.generation, head.snapshot.entries.len());
                            newest = Some(newest.map_or(item, |old: (u64, usize)| old.max(item)));
                        }
                    }
                }
                lines.push(format!(
                    "{name}: {} · vibe tg spot pkg list {name}",
                    newest.map_or_else(
                        || "no cached META".into(),
                        |(g, n)| format!("{n} cached versions (META {g})")
                    )
                ));
            }
        }
        if lines.is_empty() {
            lines.push("No local Spot repositories configured".into());
        }
    }
    lines.join("\n")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_registry_rows_need_no_credentials() {
        let root = tempfile::tempdir().unwrap();
        let r = vibe_core::manifest::RegistrySection::new_spot(
            "cache-demo",
            vibe_core::spot::SpotRegistryConfig {
                registry: vibe_core::spot::SpotEndpointDecl {
                    r#type: Some(vibe_core::spot::SpotTransportKind::Telegram),
                    url: Some("https://t.me/test".into()),
                },
                data: None,
                depth: Some(5),
                account: None,
                repo_id: Some("demo".into()),
                key_ref: None,
            },
        );
        vibe_registry::spot::manager::save_new_spot_entry(&root.path().join("registry.toml"), r)
            .unwrap();
        assert!(inventory("vibe.prefs.spot.repositories", root.path()).contains("depth=5"));
        assert!(
            inventory("vibe.prefs.spot.packages", root.path())
                .contains("cache-demo: no cached META")
        );
        assert!(!root.path().join("tg").exists());
        let m = AccountManager::from_settings_dir(root.path());
        std::fs::create_dir_all(m.layout().private_dir()).unwrap();
        std::fs::write(m.layout().accounts_file(),"schema=1\ndefault_account_id='acct_1'\n[[accounts]]\naccount_id='acct_1'\nalias='reader'\nuser_id='1'\ndisplay_name='Reader'\n").unwrap();
        let rows = inventory("vibe.prefs.spot.accounts", root.path());
        assert!(
            rows.contains("reader (default) · Reader · session=missing"),
            "{rows}"
        );
    }
}
