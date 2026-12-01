//! Read-only search projection and exact account/repository navigation.
use super::{Row, TgState, data};
use crate::commands::tg_i18n::UiLang;

pub(in crate::commands::workspace_tui) struct SearchEntry {
    pub title: String,
    pub subtitle: String,
    pub account: Option<String>,
    pub repo: Option<String>,
}

impl TgState {
    pub(in crate::commands::workspace_tui) fn torrent_search_entries(
        &self,
    ) -> Vec<(String, String, String)> {
        self.snapshot
            .torrent
            .entries
            .iter()
            .map(|e| {
                (
                    super::torrent_data::text(&e.name),
                    format!(
                        "{} · {} · {}",
                        super::torrent_data::text(e.package_coord.as_deref().unwrap_or("")),
                        super::torrent_data::text(e.repo_name.as_deref().unwrap_or("")),
                        e.info_hash
                    ),
                    e.info_hash.clone(),
                )
            })
            .collect()
    }
    pub(in crate::commands::workspace_tui) fn select_torrent(&mut self, hash: &str) -> bool {
        if !self
            .snapshot
            .torrent
            .entries
            .iter()
            .any(|e| e.info_hash == hash)
        {
            return false;
        }
        self.reset_filter();
        self.torrent_collapsed = false;
        self.focus = super::NetworkFocus::Tree;
        if let Some(i) = self.rows().iter().position(|r| matches!(r, Row::TorrentItem(i) if self.snapshot.torrent.entries[*i].info_hash == hash)) {
            self.selected = i; return true;
        }
        false
    }

    /// Call once outside rendering, then poll even while another screen is active.
    /// Unlike activation, this does not connect to a daemon or start a transport.
    pub(in crate::commands::workspace_tui) fn prepare_search(&mut self) {
        if self.refreshed.is_some() || self.loading {
            return;
        }
        self.loading = true;
        self.refreshed = Some(std::time::Instant::now());
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(data::load_for_search());
        });
    }

    /// Drain completed snapshots without scheduling the screen's periodic IPC refresh.
    pub(in crate::commands::workspace_tui) fn poll_search(&mut self) -> bool {
        if self.loading { self.poll() } else { false }
    }

    pub(in crate::commands::workspace_tui) fn search_entries(
        &self,
        lang: UiLang,
    ) -> Vec<SearchEntry> {
        let mut entries = vec![
            SearchEntry {
                title: lang.tr("Telegram daemon", "Демон Telegram").into(),
                subtitle: if self.snapshot.daemon.running {
                    lang.tr("Running", "Запущен")
                } else {
                    lang.tr(
                        "Local status · not probed",
                        "Локальный статус · не проверен",
                    )
                }
                .into(),
                account: None,
                repo: None,
            },
            SearchEntry {
                title: lang.tr("Telegram cache", "Кэш Telegram").into(),
                subtitle: format!("{} bytes / байт", self.snapshot.cache_bytes),
                account: None,
                repo: None,
            },
        ];
        for account in &self.snapshot.accounts {
            entries.push(SearchEntry {
                title: format!(
                    "{}{}",
                    if account.is_default { "★ " } else { "" },
                    data::label(&account.alias)
                ),
                subtitle: format!(
                    "{} · {}",
                    data::label(&account.display_name),
                    if account.session_present {
                        lang.tr("session present", "сессия сохранена")
                    } else {
                        lang.tr("login required", "нужен вход")
                    }
                ),
                account: Some(account.alias.clone()),
                repo: None,
            });
            for repo in &account.repos {
                entries.push(repo_entry(repo, Some(&account.alias)));
            }
        }
        entries.extend(
            self.snapshot
                .unbound
                .iter()
                .map(|repo| repo_entry(repo, None)),
        );
        entries
    }

    /// Unfold the owning account before selecting; never substitutes another target.
    pub(in crate::commands::workspace_tui) fn select_search_target(
        &mut self,
        account: Option<&str>,
        repo: Option<&str>,
    ) -> bool {
        // An exact jump is never constrained by an old inline filter or root fold.
        self.reset_filter();
        self.provider_collapsed = false;
        self.focus = super::NetworkFocus::Tree;
        if let Some(name) = repo {
            let owner = self.snapshot.accounts.iter().position(|a| {
                account.is_none_or(|alias| a.alias == alias)
                    && a.repos.iter().any(|r| r.name == name)
            });
            if let Some(i) = owner {
                self.collapsed.remove(&self.snapshot.accounts[i].alias);
            } else if account.is_none() && self.snapshot.unbound.iter().any(|r| r.name == name) {
                self.unbound_collapsed = false;
            } else {
                return false;
            }
            let position = self.rows().iter().position(|row| {
                matches!(row,
                Row::SpotRepo(a, j) if *a == owner && self.repo(*a, *j).is_some_and(|r| r.name == name))
            });
            if let Some(index) = position {
                self.selected = index;
                return true;
            }
            return false;
        }
        if let Some(alias) = account {
            let position = self.rows().iter().position(|row| {
                matches!(row,
                Row::TelegramAccount(i) if self.snapshot.accounts[*i].alias == alias)
            });
            if let Some(index) = position {
                self.selected = index;
                return true;
            }
            return false;
        }
        self.selected = 0;
        true
    }
}

fn repo_entry(repo: &data::Repo, account: Option<&str>) -> SearchEntry {
    SearchEntry {
        title: data::label(&repo.name),
        subtitle: format!("spot:{} · {}", repo.mode, data::label(&repo.channel_label)),
        account: account.map(str::to_owned),
        repo: Some(repo.name.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn collection_and_exact_jump_include_folded_and_unbound_repos() {
        let mut state = TgState::default();
        state.snapshot.accounts.push(data::Account {
            alias: "work".into(),
            display_name: "Alice".into(),
            repos: vec![data::Repo {
                name: "one".into(),
                ..Default::default()
            }],
            ..Default::default()
        });
        state.snapshot.unbound.push(data::Repo {
            name: "two".into(),
            ..Default::default()
        });
        state.collapsed.insert("work".into());
        state.unbound_collapsed = true;
        assert_eq!(state.search_entries(UiLang::En).len(), 5);
        assert!(state.select_search_target(Some("work"), Some("one")));
        assert_eq!(state.row_key(), Some((2, "one".into())));
        assert!(!state.select_search_target(Some("missing"), Some("one")));
        assert!(state.select_search_target(None, Some("two")));
        assert_eq!(state.row_key(), Some((2, "two".into())));
        assert!(state.select_search_target(Some("work"), None));
        assert_eq!(state.row_key(), Some((0, "work".into())));
    }
    #[test]
    fn search_never_projects_sensitive_metadata() {
        let mut state = TgState::default();
        state.snapshot.accounts.push(data::Account {
            alias: "token-SENTINEL".into(),
            display_name: "+12025550123".into(),
            ..Default::default()
        });
        let text = state
            .search_entries(UiLang::Ru)
            .into_iter()
            .map(|e| format!("{} {}", e.title, e.subtitle))
            .collect::<String>();
        assert!(!text.contains("SENTINEL") && !text.contains("12025550123"));
    }
}
