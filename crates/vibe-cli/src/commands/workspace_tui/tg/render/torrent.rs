#![deny(unsafe_code)]
//! BitTorrent details consume only the already-loaded local snapshot.
use super::super::torrent_data::text;
use super::*;
use vibe_registry::spot::torrent::config::TorrentRole;

pub(super) fn draw(state: &TgState, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
    let torrent = &state.snapshot.torrent;
    let mut lines = if let Some(NetworkNode::TorrentItem(i)) = state.selected_node() {
        let Some(entry) = torrent.entries.get(i) else {
            return;
        };
        let mut lines = vec![
            Line::styled(
                text(entry.package_coord.as_deref().unwrap_or(&entry.name)),
                theme.title(),
            ),
            Line::raw(text(&entry.name)),
            Line::raw(format!(
                "{}: {}",
                lang.tr("Repository", "Репозиторий"),
                text(entry.repo_name.as_deref().unwrap_or("—"))
            )),
            Line::styled(
                if entry.encrypted {
                    lang.tr("[Encrypted VBSP]", "[Шифрование VBSP]")
                } else {
                    lang.tr("[Plain]", "[Без шифрования]")
                },
                theme.ref_badge(),
            ),
            Line::raw(match entry.role {
                TorrentRole::Seed => lang.tr("Seed", "Раздача"),
                TorrentRole::Downloaded => lang.tr("Downloaded", "Загружено"),
            }),
            Line::styled(
                if entry.paused {
                    lang.tr("⏸ Paused", "⏸ Пауза")
                } else {
                    lang.tr("● Active", "● Активен")
                },
                if entry.paused {
                    theme.dim()
                } else {
                    theme.success()
                },
            ),
            Line::raw(format!("InfoHash: {}", text(&entry.info_hash))),
            Line::raw(ui::format_bytes(entry.total_bytes, lang)),
            Line::styled(lang.tr("Trackers", "Трекеры"), theme.title()),
        ];
        lines.extend(
            entry
                .trackers
                .iter()
                .map(|t| Line::raw(crate::commands::torrent_output::safe_tracker(t))),
        );
        lines.push(Line::raw(crate::commands::torrent_output::safe_magnet(
            &entry.magnet_uri,
        )));
        lines
    } else {
        let settings = &torrent.settings;
        let seeds = torrent
            .entries
            .iter()
            .filter(|e| e.role == TorrentRole::Seed)
            .count();
        let downloaded = torrent.entries.len().saturating_sub(seeds);
        let paused = torrent.entries.iter().filter(|e| e.paused).count();
        let mut lines = vec![
            Line::styled(
                if torrent.seeder_running {
                    format!(
                        "{} (PID {})",
                        lang.tr("● Seeder running", "● Раздача запущена"),
                        torrent
                            .seeder_pid
                            .map_or_else(|| "—".into(), |p| p.to_string())
                    )
                } else {
                    lang.tr("○ Seeder stopped", "○ Раздача остановлена").into()
                },
                if torrent.seeder_running {
                    theme.success()
                } else {
                    theme.dim()
                },
            ),
            Line::raw(format!(
                "{}: {}",
                lang.tr("Listen", "Адрес"),
                text(torrent.seeder_listen_addr.as_deref().unwrap_or("—"))
            )),
            Line::raw(format!(
                "[DHT {}] [uTP {}] [UPnP {}]",
                flag(settings.dht_enabled),
                flag(settings.utp_enabled),
                flag(settings.upnp_enabled)
            )),
            Line::raw(format!(
                "[{} {}]",
                lang.tr("Keep seeding", "Продолжать раздачу"),
                flag(settings.keep_seeding_after_download)
            )),
            Line::raw(format!(
                "{}: {seeds} · {}: {downloaded} · {}: {paused}",
                lang.tr("Seeds", "Раздачи"),
                lang.tr("Downloaded", "Загрузки"),
                lang.tr("Paused", "Пауза")
            )),
            Line::raw(format!(
                "{}: {}",
                lang.tr("Local seed bytes", "Локальные данные"),
                ui::format_bytes(torrent.total_bytes, lang)
            )),
            Line::styled(
                lang.tr("Default trackers", "Трекеры по умолчанию"),
                theme.title(),
            ),
        ];
        lines.extend(
            settings
                .default_trackers
                .iter()
                .map(|t| Line::raw(crate::commands::torrent_output::safe_tracker(t))),
        );
        if torrent.entries.is_empty() {
            lines.push(Line::styled(
                lang.tr("No local torrents", "Нет локальных торрентов"),
                theme.dim(),
            ));
        }
        lines
    };
    for line in &mut lines {
        chrome(line, theme);
    }
    Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .render(area, buf);
}
fn flag(value: bool) -> &'static str {
    if value { "●" } else { "○" }
}
