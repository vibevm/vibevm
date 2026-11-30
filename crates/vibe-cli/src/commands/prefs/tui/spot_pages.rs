//! Offline Spot inventory: never construct a transport, read a session, or probe a registry.
use super::{
    form::default_body,
    registry::{BodyCtx, PageBody, PageDecl},
};
use std::path::Path;
use vibe_registry::spot::{accounts::AccountManager, manager::list_spot_repos, peers::CachedHead};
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
    let l = crate::commands::tg_i18n::from_path(&root.join("settings.toml"));
    let m = AccountManager::from_settings_dir(root);
    let mut lines = Vec::new();
    let accounts = if m.layout().accounts_file().is_file() {
        match m.list_accounts() {
            Ok(a) => a,
            Err(_) => {
                return l
                    .tr(
                        "Cannot read local Telegram account inventory",
                        "Не удалось прочитать локальные учётные записи Telegram",
                    )
                    .into();
            }
        }
    } else {
        Vec::new()
    };
    if id.ends_with(".accounts") {
        for a in accounts {
            lines.push(format!(
                "{}{} · {} · {}={} · {} {}",
                visible(&a.alias),
                if a.is_default {
                    l.tr(" (default)", " (по умолчанию)")
                } else {
                    ""
                },
                visible(&a.display_name),
                l.tr("session", "сеанс"),
                if a.session_present {
                    l.tr("present", "есть")
                } else {
                    l.tr("missing", "отсутствует")
                },
                a.cache_bytes,
                l.tr("cache bytes", "байт кэша")
            ));
        }
        lines.push(crate::commands::tg_i18n::notice(l).into());
        lines.push("vibe tg login | vibe tg list".into());
    } else {
        let Ok(repos) = list_spot_repos(&root.join("registry.toml")) else {
            return l
                .tr(
                    "Cannot read local registry configuration",
                    "Не удалось прочитать настройки репозиториев",
                )
                .into();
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
                    "{name} · {}={} {}={} {}={} ID={} {}={} {}={scheme}",
                    l.tr("enabled", "включён"),
                    r.enabled,
                    l.tr("depth", "глубина"),
                    r.depth.unwrap_or(20),
                    l.tr("account", "учётная запись"),
                    visible(account),
                    visible(r.repo_id.as_deref().unwrap_or("unknown")),
                    l.tr("supported", "поддерживается"),
                    r.route_supported,
                    l.tr("scheme", "схема")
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
                        let p = child.path().join(if r.carrier.is_some() {
                            "raw-head.json"
                        } else if r.key_ref.is_some() {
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
                    "{name}: {} · vibe registry spot pkg list {name}",
                    newest.map_or_else(
                        || l.tr("no cached META", "в кэше нет META").into(),
                        |(g, n)| format!(
                            "{n} {} (META {g})",
                            l.tr("cached versions", "версий в кэше")
                        )
                    )
                ));
            }
        }
        if lines.is_empty() {
            lines.push(
                l.tr(
                    "No local Spot repositories configured",
                    "Нет настроенных локальных репозиториев Spot",
                )
                .into(),
            );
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
                carrier: None,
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
    #[test]
    fn russian_offline_inventory() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(
            root.path().join("settings.toml"),
            "[vibe.ui]\nlanguage='ru'\n",
        )
        .unwrap();
        assert!(inventory("vibe.prefs.spot.repositories", root.path()).contains("Нет настроенных"));
        assert!(!root.path().join("tg").exists());
    }
}
