//! Local torrent commands; only `seed` creates a network session.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ROUTE");
use super::{
    secrets::admitted_settings,
    tg_i18n::tr,
    tg_ui,
    torrent_output::{safe_magnet, safe_tracker},
};
use crate::{
    cli::torrent::{TorrentArgs, TorrentSettingsArgs, TorrentSubcommand},
    output,
};
use anyhow::{Result, ensure};
use serde::Serialize;
use serde_json::json;
use std::path::Path;
use vibe_registry::spot::torrent::config::{TorrentRole, TorrentSettings, TorrentStore};
use vibe_safefs::Project;

mod seed;
pub(crate) mod snapshot;
#[cfg(test)]
mod tests;

pub(crate) fn validate_tracker(value: &str) -> Result<()> {
    super::torrent_output::validate_tracker(value)
}

pub fn run(ctx: &output::Context, args: TorrentArgs, offline: bool) -> Result<()> {
    let settings = admitted_settings()?;
    run_at(ctx, args, offline, &settings)
}

pub(super) fn run_at(
    ctx: &output::Context,
    args: TorrentArgs,
    offline: bool,
    root: &Path,
) -> Result<()> {
    match args.command {
        TorrentSubcommand::Status => {
            let state = snapshot::load_snapshot(root)?;
            let seeds = state
                .entries
                .iter()
                .filter(|e| e.role == TorrentRole::Seed)
                .count();
            let downloaded = state
                .entries
                .iter()
                .filter(|e| e.role == TorrentRole::Downloaded)
                .count();
            let paused = state.entries.iter().filter(|e| e.paused).count();
            let report = json!({"settings": public_settings(&state.settings), "seeder": state.seeder,
                "total": state.entries.len(), "seeds": seeds, "downloaded": downloaded,
                "paused": paused, "total_bytes": state.total_bytes});
            if ctx.is_json() {
                return ctx.emit_json(&report);
            }
            let seeder = if state.seeder.running {
                tr("running", "работает")
            } else if state.seeder.stale {
                tr("stopped (stale record)", "остановлен (устаревшая запись)")
            } else {
                tr("stopped", "остановлен")
            };
            tg_ui::done(
                ctx,
                tr("BitTorrent status", "Состояние BitTorrent"),
                &[
                    (tr("Seeder", "Сидер"), seeder.into()),
                    (
                        "PID",
                        state
                            .seeder
                            .pid
                            .map(|pid| pid.to_string())
                            .unwrap_or_else(|| "—".into()),
                    ),
                    (
                        tr("Listen address", "Адрес прослушивания"),
                        state.seeder.listen_addr.unwrap_or_else(|| "—".into()),
                    ),
                    (tr("Total", "Всего"), state.entries.len().to_string()),
                    (tr("Seeds", "Раздачи"), seeds.to_string()),
                    (tr("Downloaded", "Загружено"), downloaded.to_string()),
                    (tr("Paused", "Приостановлено"), paused.to_string()),
                    (
                        tr("Local bytes", "Локальные байты"),
                        state.total_bytes.to_string(),
                    ),
                ],
            );
            show_settings(ctx, &state.settings)
        }
        TorrentSubcommand::List => {
            let state = snapshot::load_snapshot(root)?;
            let entries = state
                .entries
                .iter()
                .map(|e| {
                    json!({
                        "info_hash": e.info_hash, "name": e.name, "package_coord": e.package_coord,
                        "repo_name": e.repo_name, "encrypted": e.encrypted, "role": e.role,
                        "paused": e.paused, "total_bytes": e.total_bytes,
                        "trackers": e.trackers.iter().map(|t| safe_tracker(t)).collect::<Vec<_>>(),
                        "magnet_uri": safe_magnet(&e.magnet_uri)
                    })
                })
                .collect::<Vec<_>>();
            if ctx.is_json() {
                return ctx.emit_json(&json!({"entries": entries}));
            }
            tg_ui::done(
                ctx,
                tr("Local torrents", "Локальные торренты"),
                &[(tr("Total", "Всего"), entries.len().to_string())],
            );
            for entry in &state.entries {
                tg_ui::done(
                    ctx,
                    &entry.name,
                    &[
                        ("InfoHash", entry.info_hash.clone()),
                        (
                            tr("Package", "Пакет"),
                            entry.package_coord.clone().unwrap_or_default(),
                        ),
                        (
                            tr("Repository", "Репозиторий"),
                            entry.repo_name.clone().unwrap_or_default(),
                        ),
                        (tr("Encrypted", "Шифрование"), yes(entry.encrypted).into()),
                        (
                            tr("Role", "Роль"),
                            if entry.role == TorrentRole::Seed {
                                tr("Seed", "Раздача")
                            } else {
                                tr("Downloaded", "Загружено")
                            }
                            .into(),
                        ),
                        (tr("Paused", "Приостановлено"), yes(entry.paused).into()),
                        (tr("Bytes", "Байты"), entry.total_bytes.to_string()),
                        (
                            tr("Trackers", "Трекеры"),
                            entry
                                .trackers
                                .iter()
                                .map(|t| safe_tracker(t))
                                .collect::<Vec<_>>()
                                .join(", "),
                        ),
                        ("Magnet", safe_magnet(&entry.magnet_uri)),
                    ],
                );
            }
            Ok(())
        }
        TorrentSubcommand::Seed(args) => {
            ensure!(
                !offline,
                "{}",
                tr(
                    "seeding requires network access; remove --offline",
                    "для раздачи нужен доступ к сети; уберите --offline"
                )
            );
            seed::run(ctx, root, args)
        }
        TorrentSubcommand::Settings(args) => {
            if !args.mutates() {
                return show_settings(ctx, &snapshot::load_snapshot(root)?.settings);
            }
            // Validate every requested mutation before creating local state.
            for tracker in args.add_tracker.iter().chain(&args.remove_tracker) {
                validate_tracker(tracker)?;
            }
            ensure!(
                args.timeout != Some(0),
                "download timeout must be greater than zero"
            );
            let store = open_store(root)?;
            let project = Project::open(store.root())?;
            let _lock = project.lock("settings.lock")?;
            let settings = apply_settings(store.load_settings()?, args);
            store.save_settings(&settings)?;
            show_settings(ctx, &settings)
        }
        TorrentSubcommand::Pause { infohash } => pause(ctx, root, &infohash, true),
        TorrentSubcommand::Resume { infohash } => pause(ctx, root, &infohash, false),
        TorrentSubcommand::Remove {
            infohash,
            delete_data,
        } => {
            vibe_registry::spot::torrent::config::validate_info_hash(&infohash)?;
            let store = existing_store(root)?;
            ensure!(
                store.remove_entry(&infohash, delete_data)?,
                "torrent catalog entry not found"
            );
            respond(
                ctx,
                tr("Torrent removed", "Торрент удалён"),
                &json!({"info_hash": infohash, "removed": true, "delete_data": delete_data}),
                &[
                    ("InfoHash", infohash),
                    (
                        tr("Data deleted", "Данные удалены"),
                        yes(delete_data).into(),
                    ),
                ],
            )
        }
    }
}

fn pause(ctx: &output::Context, root: &Path, hash: &str, paused: bool) -> Result<()> {
    vibe_registry::spot::torrent::config::validate_info_hash(hash)?;
    existing_store(root)?.set_paused(hash, paused)?;
    respond(
        ctx,
        if paused {
            tr("Torrent paused", "Торрент приостановлен")
        } else {
            tr("Torrent resumed", "Торрент возобновлён")
        },
        &json!({"info_hash": hash, "paused": paused}),
        &[("InfoHash", hash.into())],
    )
}

fn existing_store(root: &Path) -> Result<TorrentStore> {
    let project = Project::open(root)?;
    ensure!(
        project.dir_if_present(&["torrent"])?.is_some(),
        "torrent catalog entry not found"
    );
    TorrentStore::open(root)
}

pub(super) fn open_store(root: &Path) -> Result<TorrentStore> {
    // Walk from the filesystem anchor: never create state through a symlink.
    let anchor = root
        .ancestors()
        .last()
        .ok_or_else(|| anyhow::anyhow!("settings root unavailable"))?;
    let project = Project::open(anchor)?;
    let names = root
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(s) => Some(s.to_str()),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| anyhow::anyhow!("invalid settings path"))?;
    project.dir(&names, true)?;
    TorrentStore::open(root)
}

fn apply_settings(mut settings: TorrentSettings, args: TorrentSettingsArgs) -> TorrentSettings {
    if let Some(v) = args.dht {
        settings.dht_enabled = v;
    }
    if let Some(v) = args.utp {
        settings.utp_enabled = v;
    }
    if let Some(v) = args.upnp {
        settings.upnp_enabled = v;
    }
    if args.auto_port {
        settings.listen_port = None;
    }
    if let Some(v) = args.port {
        settings.listen_port = Some(v);
    }
    if let Some(v) = args.keep_seeding {
        settings.keep_seeding_after_download = v;
    }
    if let Some(v) = args.timeout {
        settings.download_timeout_secs = v;
    }
    if args.clear_trackers {
        settings.default_trackers.clear();
    }
    settings
        .default_trackers
        .retain(|t| !args.remove_tracker.contains(t));
    for tracker in args.add_tracker {
        if !settings.default_trackers.contains(&tracker) {
            settings.default_trackers.push(tracker);
        }
    }
    settings
}

fn public_settings(settings: &TorrentSettings) -> TorrentSettings {
    TorrentSettings {
        default_trackers: settings
            .default_trackers
            .iter()
            .map(|t| safe_tracker(t))
            .collect(),
        ..settings.clone()
    }
}

fn yes(value: bool) -> &'static str {
    if value {
        tr("yes", "да")
    } else {
        tr("no", "нет")
    }
}

fn respond(
    ctx: &output::Context,
    title: &str,
    report: &impl Serialize,
    fields: &[(&str, String)],
) -> Result<()> {
    if ctx.is_json() {
        ctx.emit_json(report)
    } else {
        tg_ui::done(ctx, title, fields);
        Ok(())
    }
}

fn show_settings(ctx: &output::Context, settings: &TorrentSettings) -> Result<()> {
    respond(
        ctx,
        tr("BitTorrent settings", "Настройки BitTorrent"),
        &public_settings(settings),
        &[
            ("DHT", yes(settings.dht_enabled).into()),
            ("uTP", yes(settings.utp_enabled).into()),
            ("UPnP", yes(settings.upnp_enabled).into()),
            (
                tr("Listen port", "Порт прослушивания"),
                settings
                    .listen_port
                    .map(|p| p.to_string())
                    .unwrap_or_else(|| tr("automatic", "автоматически").into()),
            ),
            (
                tr("Trackers", "Трекеры"),
                settings
                    .default_trackers
                    .iter()
                    .map(|t| safe_tracker(t))
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            (
                tr("Keep seeding", "Продолжать раздачу"),
                yes(settings.keep_seeding_after_download).into(),
            ),
            (
                tr("Download timeout (seconds)", "Таймаут загрузки (секунды)"),
                settings.download_timeout_secs.to_string(),
            ),
        ],
    )
}
