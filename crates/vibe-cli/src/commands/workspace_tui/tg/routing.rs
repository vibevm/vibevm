#![deny(unsafe_code)]
//! Transport tree, context hints and local filter projection. No transport calls.
use super::{TgState, data};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::system::{hint_bar::HintEntry, modal::*},
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TransportKind {
    Telegram,
    Torrent,
    Hosts,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NetworkNode {
    Provider(TransportKind),
    TorrentItem(usize),
    TelegramAccount(usize),
    TelegramUnbound,
    SpotRepo(Option<usize>, usize),
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum NetworkFocus {
    #[default]
    Tree,
    Details,
}
impl TgState {
    pub(super) fn selected_node(&self) -> Option<NetworkNode> {
        self.rows().get(self.selected).copied()
    }
    pub(super) fn rows(&self) -> Vec<NetworkNode> {
        let mut rows = vec![NetworkNode::Provider(TransportKind::Telegram)];
        let filtering = !self.filter.is_empty();
        if self.provider_collapsed && !filtering {
            self.torrent_rows(&mut rows);
            rows.push(NetworkNode::Provider(TransportKind::Hosts));
            return rows;
        }
        for (i, account) in self.snapshot.accounts.iter().enumerate() {
            let matches = self.matches(&account.alias) || self.matches(&account.display_name);
            let repos: Vec<_> = account
                .repos
                .iter()
                .enumerate()
                .filter(|(_, repo)| !filtering || matches || self.repo_matches(repo))
                .map(|(j, _)| NetworkNode::SpotRepo(Some(i), j))
                .collect();
            if !filtering || matches || !repos.is_empty() {
                rows.push(NetworkNode::TelegramAccount(i));
                if filtering || !self.collapsed.contains(&account.alias) {
                    rows.extend(repos);
                }
            }
        }
        let repos: Vec<_> = self
            .snapshot
            .unbound
            .iter()
            .enumerate()
            .filter(|(_, repo)| !filtering || self.repo_matches(repo))
            .map(|(j, _)| NetworkNode::SpotRepo(None, j))
            .collect();
        if !repos.is_empty() {
            rows.push(NetworkNode::TelegramUnbound);
            if filtering || !self.unbound_collapsed {
                rows.extend(repos);
            }
        }
        self.torrent_rows(&mut rows);
        rows.push(NetworkNode::Provider(TransportKind::Hosts));
        rows
    }
    fn torrent_rows(&self, rows: &mut Vec<NetworkNode>) {
        rows.push(NetworkNode::Provider(TransportKind::Torrent));
        if self.torrent_collapsed && self.filter.is_empty() {
            return;
        }
        for (i, entry) in self.snapshot.torrent.entries.iter().enumerate() {
            let query = self.filter.to_lowercase();
            if query.is_empty()
                || [
                    &entry.name,
                    entry.package_coord.as_deref().unwrap_or(""),
                    entry.repo_name.as_deref().unwrap_or(""),
                ]
                .iter()
                .any(|s| s.to_lowercase().contains(&query))
                || entry.info_hash.starts_with(&query)
            {
                rows.push(NetworkNode::TorrentItem(i));
            }
        }
    }
    fn matches(&self, value: &str) -> bool {
        // Match only the sanitized projection that the user is allowed to see.
        data::label(value)
            .to_lowercase()
            .contains(&self.filter.to_lowercase())
    }
    fn repo_matches(&self, repo: &data::Repo) -> bool {
        self.matches(&repo.name) || self.matches(&repo.channel_label)
    }
    pub(super) fn context_help(&self, lang: UiLang) -> String {
        self.legend(self.context_text(lang))
    }
    pub(super) fn context_text(&self, lang: UiLang) -> &'static str {
        match self.selected_node() {
            Some(NetworkNode::Provider(TransportKind::Hosts)) => lang.tr("Left/Right select · D default · + add · P test · F forget","Влево/вправо выбор · D по умолчанию · + добавить · П связь · F забыть"),
            Some(NetworkNode::Provider(TransportKind::Torrent)) => lang.tr(
                "d DHT · u uTP · U UPnP · t add tracker · Space fold · R refresh",
                "d DHT · u uTP · U UPnP · t добавить трекер · Пробел свернуть · R обновить"),
            Some(NetworkNode::TorrentItem(_)) => lang.tr(
                "p pause/resume · s share magnet · x remove · R refresh",
                "p пауза/продолжить · s поделиться magnet · x удалить · R обновить"),
            Some(NetworkNode::Provider(TransportKind::Telegram)) | None => lang.tr(
                "l login · S check all · D start · K stop · X stop all · P write PIN · u social-link · a/F2 actions",
                "l вход · S проверить все · D запуск · K стоп · X стоп все · P PIN записи · u ссылка · a/F2 действия"),
            Some(NetworkNode::TelegramAccount(_)) => lang.tr(
                "d default · s status · n rename · c create Spot · x remove · X revoke · Space fold · a/F2 actions",
                "d основная · s статус · n имя · c создать Spot · x удалить · X отозвать · Пробел свернуть · a/F2 действия"),
            Some(NetworkNode::SpotRepo(..)) => lang.tr(
                "Enter open in Repos · s share · b rebind · t toggle · i info · a/F2 actions",
                "Enter открыть · s поделиться · b привязать · t вкл/выкл · i сведения · a/F2 действия"),
            Some(NetworkNode::TelegramUnbound) => lang.tr(
                "f rebind all · Space fold · a/F2 actions",
                "f привязать все · Пробел свернуть · a/F2 действия"),
        }
    }
    pub(super) fn global_help(&self, lang: UiLang) -> String {
        self.legend(self.global_text(lang))
    }
    pub(super) fn global_text(&self, lang: UiLang) -> &'static str {
        if !self.telegram_selected() {
            return lang.tr(
                "F1 Search · / Filter · ? Help · Tab focus · q Quit",
                "F1 Поиск · / Фильтр · ? Справка · Tab фокус · q Выход",
            );
        }
        lang.tr(
            "C Cache & Restore · F1 Search · / Filter · ? Help · Tab focus · q Quit",
            "C Кэш и восстановление · F1 Поиск · / Фильтр · ? Справка · Tab фокус · q Выход",
        )
    }
    pub(super) fn reset_filter(&mut self) {
        let selected = self.row_key();
        self.filter.clear();
        self.filter_active = false;
        self.restore_selection(selected);
    }
    pub(super) fn restore_selection(&mut self, selected: Option<(u8, String)>) {
        let rows = self.rows();
        self.selected = selected
            .and_then(|key| rows.iter().position(|row| self.key(row) == key))
            .unwrap_or_else(|| self.selected.min(rows.len().saturating_sub(1)));
    }
    pub(super) fn fold(&mut self, expand: Option<bool>) {
        match self.selected_node() {
            Some(NetworkNode::Provider(TransportKind::Torrent)) => {
                self.torrent_collapsed = !expand.unwrap_or(self.torrent_collapsed);
            }
            Some(NetworkNode::TorrentItem(_)) if expand == Some(false) => {
                if let Some(i) = self
                    .rows()
                    .iter()
                    .position(|r| *r == NetworkNode::Provider(TransportKind::Torrent))
                {
                    self.selected = i;
                }
            }
            Some(NetworkNode::Provider(TransportKind::Telegram)) => {
                self.provider_collapsed = !expand.unwrap_or(self.provider_collapsed);
            }
            Some(NetworkNode::TelegramAccount(i)) => {
                let alias = self.snapshot.accounts[i].alias.clone();
                let expanded = expand.unwrap_or(self.collapsed.contains(&alias));
                if expanded {
                    self.collapsed.remove(&alias);
                } else {
                    self.collapsed.insert(alias);
                }
            }
            Some(NetworkNode::TelegramUnbound) => {
                self.unbound_collapsed = !expand.unwrap_or(self.unbound_collapsed);
            }
            Some(NetworkNode::SpotRepo(owner, _)) if expand == Some(false) => {
                let parent = owner
                    .map(NetworkNode::TelegramAccount)
                    .unwrap_or(NetworkNode::TelegramUnbound);
                if let Some(index) = self.rows().iter().position(|node| *node == parent) {
                    self.selected = index;
                }
            }
            _ => {}
        }
    }
}

pub(super) fn draw_inline(
    state: &TgState,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
) {
    if state.help_open {
        let context = state.context_help(lang);
        let global = state.global_help(lang);
        let nav = format!(
            "{}/{} {} · {}/{} {}",
            state.shortcut("up", "↑"),
            state.shortcut("down", "↓"),
            lang.tr("select", "выбор"),
            state.shortcut("collapse", "←"),
            state.shortcut("expand", "→"),
            lang.tr("fold", "свернуть")
        );
        Modal::paint(
            area,
            &ModalSpec {
                kind: ModalKind::Message,
                title: lang.tr("Network Help", "Справка: сеть"),
                blocks: vec![
                    ModalBlock::Paragraph(&context),
                    ModalBlock::Paragraph(&global),
                    ModalBlock::Note(&nav),
                ],
                buttons: vec![],
                focused_button: 0,
                max_width: 100,
                max_height: area.height,
                hint_entries: vec![HintEntry {
                    key: "Esc",
                    label: lang.tr("Close", "Закрыть"),
                    priority: 0,
                    is_help: false,
                }],
            },
            theme,
            buf,
        );
    }
}
