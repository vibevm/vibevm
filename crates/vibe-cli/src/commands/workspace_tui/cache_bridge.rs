#![deny(unsafe_code)]
//! Offline cache snapshots load outside draw; mutations pass through the normal job runner.
use super::{cache_ui::*, *};
use crate::cli::{SpotCacheCommand, SpotPeerKindArg, SpotRestoreArgs, TgSpotSubcommand};
use std::{
    path::Path,
    sync::mpsc::{self, Receiver, TryRecvError},
};
use vibe_registry::spot::cache_ops::{self, CachePruneSelection, PackageSelection};

pub(super) enum CacheJob {
    Prune(PrunePlan),
    Warm(String, String),
    Restore(RestoreRequest),
}
impl CacheJob {
    pub(super) fn result_kind(&self) -> result_view::ResultKind {
        match self {
            Self::Restore(_) => result_view::ResultKind::Restore,
            Self::Warm(..) => result_view::ResultKind::Warm,
            Self::Prune(_) => result_view::ResultKind::CachePrune,
        }
    }
    pub(super) fn execute(
        self,
        settings: &Path,
        offline: bool,
        ctx: &crate::output::Context,
    ) -> Result<()> {
        let cmd = match self {
            Self::Prune(plan) => {
                let mut sel = CachePruneSelection::default();
                for t in plan.targets {
                    match t {
                        PruneTarget::Repo { repo_id } => sel.repos.push(repo_id),
                        PruneTarget::Package {
                            repo_id,
                            group,
                            name,
                            version,
                            content_sha256,
                        } => sel.packages.push(PackageSelection {
                            repo_id,
                            group,
                            name,
                            version,
                            content_sha256,
                        }),
                    }
                }
                return ctx.emit_json(&cache_ops::prune_cache_entries_checked(
                    settings,
                    &sel,
                    &plan.fingerprint,
                )?);
            }
            Self::Warm(id, fp) => {
                let r = reviewed(settings, &id, &fp)?;
                TgSpotSubcommand::Cache {
                    command: SpotCacheCommand::Warm { repo: r.repo_alias },
                }
            }
            Self::Restore(r) => {
                let src = reviewed(settings, &r.source_cache_id, &r.fingerprint)?;
                TgSpotSubcommand::RestoreFromCache(SpotRestoreArgs {
                    source: src.repo_id,
                    expected_source_generation: src.meta_generation,
                    alias: r.new_alias,
                    title: r.new_title,
                    account: r.target_account,
                    raw: r.mode == RestoreMode::Raw,
                    plain: r.mode == RestoreMode::Plain,
                    kind: match r.chat_kind {
                        ChatKind::PrivateChannel => SpotPeerKindArg::PrivateChannel,
                        ChatKind::PublicChannel => SpotPeerKindArg::PublicChannel,
                        ChatKind::Supergroup => SpotPeerKindArg::Supergroup,
                    },
                    handle: r.handle,
                    about: None,
                    export_access: r.export_access_path.map(PathBuf::from),
                    allow_partial: r.allow_partial,
                    delay_min_ms: 1500,
                    delay_max_ms: 3500,
                })
            }
        };
        super::super::tg_spot::run_spot_repo_cmd(ctx, settings, cmd, offline)
    }
}
fn reviewed(settings: &Path, id: &str, fp: &str) -> Result<cache_ops::CachedRepository> {
    let inventory = cache_ops::inspect_local_cache(settings)?;
    anyhow::ensure!(
        inventory.fingerprint == fp,
        "Local cache changed; review a fresh snapshot"
    );
    inventory
        .repositories
        .into_iter()
        .find(|r| r.cache_id == id)
        .ok_or_else(|| anyhow::anyhow!("Selected cache bucket no longer exists"))
}
fn snapshot(settings: &Path) -> Result<CacheSnapshot> {
    let inventory = cache_ops::inspect_local_cache(settings)?;
    let accounts = super::super::tg::account_manager(settings);
    let accounts = if accounts.layout().accounts_file().is_file() {
        accounts
            .list_accounts()?
            .into_iter()
            .map(|a| a.alias)
            .filter(|a| tui_store::safe_alias(a))
            .collect()
    } else {
        Vec::new()
    };
    let aliases = vibe_core::GlobalRegistryConfig::load_from(&settings.join("registry.toml"))?
        .registries
        .into_iter()
        .map(|r| r.name)
        .filter(|n| tui_store::safe_alias(n))
        .collect();
    Ok(CacheSnapshot {
        fingerprint: inventory.fingerprint,
        accounts,
        existing_aliases: aliases,
        repos: inventory
            .repositories
            .into_iter()
            .map(|r| CacheRepo {
                id: r.cache_id,
                label: r.repo_alias,
                account: r.account_alias.unwrap_or(r.account_id),
                generation: r.meta_generation,
                meta_bytes: r.meta_bytes,
                thumbnail_bytes: r.thumbnail_bytes,
                peer_bytes: r.peer_cache_bytes,
                total_bytes: r.total_bytes,
                packages: r
                    .cached_packages
                    .into_iter()
                    .map(|p| CachePackage {
                        group: p.group,
                        name: p.name,
                        version: p.version,
                        content_sha256: p.content_sha256,
                        archive_present: p.local_archive_present || p.recoverable_from_store,
                        archive_bytes: p.archive_bytes,
                        cover_present: p.cached_cover_present,
                        cover_bytes: p.cover_bytes,
                    })
                    .collect(),
            })
            .collect(),
    })
}
#[derive(Default)]
pub(super) struct CachePanel {
    ui: Option<CacheUi>,
    load: Option<Receiver<Result<CacheSnapshot>>>,
}
impl WorkspaceApp {
    pub(super) fn open_cache(&mut self) {
        let Some(layout) = &self.layout else {
            self.flash = Some(crate::commands::tree::tui::ui::Toast::new(
                self.lang
                    .tr("Cache location unavailable", "Каталог кэша недоступен"),
                crate::commands::tree::tui::ui::ToastKind::Error,
                std::time::Duration::from_secs(4),
            ));
            return;
        };
        let settings = layout.settings_dir().to_owned();
        let (tx, rx) = mpsc::channel();
        self.cache.ui = None;
        self.cache.load = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(snapshot(&settings));
        });
    }
    pub(super) fn poll_cache(&mut self) -> bool {
        let Some(rx) = &self.cache.load else {
            return false;
        };
        match rx.try_recv() {
            Ok(Ok(s)) => self.cache.ui = Some(CacheUi::new(s)),
            Err(TryRecvError::Empty) => return false,
            _ => {
                self.flash = Some(crate::commands::tree::tui::ui::Toast::new(
                    self.lang.tr(
                        "Cannot inspect local cache",
                        "Не удалось прочитать локальный кэш",
                    ),
                    crate::commands::tree::tui::ui::ToastKind::Error,
                    std::time::Duration::from_secs(4),
                ))
            }
        };
        self.cache.load = None;
        true
    }
    pub(super) fn focus_cache(&mut self, p: u8) -> bool {
        self.cache.ui.as_mut().is_some_and(|u| u.mouse_focus(p))
    }
    pub(super) fn select_cache(&mut self, p: u8, i: usize) -> bool {
        self.cache.ui.as_mut().is_some_and(|u| u.mouse_select(p, i))
    }
    pub(super) fn focus_cache_danger(&mut self, p: u64, a: bool) -> bool {
        self.cache
            .ui
            .as_mut()
            .is_some_and(|u| u.mouse_danger_focus(p, a))
    }
    pub(super) fn cache_open(&self) -> bool {
        self.cache.ui.is_some() || self.cache.load.is_some()
    }
    pub(super) fn draw_cache(&mut self, area: Rect, buf: &mut Buffer) {
        if let Some(ui) = &self.cache.ui {
            ui.draw_with_hits(area, buf, &self.theme, self.lang, &mut self.mouse.hits);
        } else if self.cache.load.is_some() {
            use crate::commands::tree::tui::ui::system::modal::*;
            self.mouse.hits.block(area);
            let spec = ModalSpec {
                kind: ModalKind::Message,
                title: self.lang.tr("Local cache", "Локальный кэш"),
                blocks: vec![ModalBlock::Paragraph(
                    self.lang.tr("Reading cache…", "Чтение кэша…"),
                )],
                buttons: vec![],
                focused_button: 0,
                max_width: 54,
                max_height: 8,
                hint_entries: vec![super::contrib::widgets::hint(
                    "Esc",
                    self.lang.tr("Back", "Назад"),
                )],
            };
            Modal::paint(area, &spec, &self.theme, buf);
        }
    }
    pub(super) fn cache_event(&mut self, event: &Event) -> Option<Control<AppEvent>> {
        use ratatui_crossterm::crossterm::event::{KeyCode, KeyEventKind};
        if self.cache.load.is_some() {
            if matches!(event, Event::Key(k) if k.kind==KeyEventKind::Press && k.code==KeyCode::Esc)
            {
                self.cache.load = None;
            }
            return Some(Control::Changed);
        }
        let ui = self.cache.ui.as_mut()?;
        let Event::Key(k) = event else {
            return Some(Control::Continue);
        };
        let job = match ui.handle(*k) {
            CacheOutcome::None => return Some(Control::Changed),
            CacheOutcome::Close => {
                self.cache.ui = None;
                return Some(Control::Changed);
            }
            CacheOutcome::Refresh => {
                self.open_cache();
                return Some(Control::Changed);
            }
            CacheOutcome::Restore(r) => CacheJob::Restore(r),
            CacheOutcome::Prune(p) => CacheJob::Prune(p),
            CacheOutcome::Warm {
                source_cache_id,
                fingerprint,
            } => CacheJob::Warm(source_cache_id, fingerprint),
        };
        let layout = self.layout.as_ref()?;
        Some(self.submit(PendingAction::Cache(layout.settings_dir().into(), job)))
    }
}
