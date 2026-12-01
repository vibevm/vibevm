//! Local cache commands; no transport is opened by inspection or cleanup.
use super::*;
use crate::cli::{SpotCacheCommand, SpotCachePruneArgs};
use vibe_registry::spot::cache_ops::{self, CacheInventory, CachePruneSelection, PackageSelection};

pub(super) fn run(
    ctx: &output::Context,
    settings: &Path,
    command: SpotCacheCommand,
    offline: bool,
) -> Result<()> {
    match command {
        SpotCacheCommand::Warm { repo } => {
            super::cache_restore_backend::warm(ctx, settings, &repo, offline)
        }
        SpotCacheCommand::Inspect => {
            let inventory = cache_ops::inspect_local_cache(settings)?;
            if ctx.is_json() {
                return ctx.emit_json(&inventory);
            }
            ctx.heading(tr("Local Spot cache", "Локальный кэш Spot"));
            ctx.step(&format!(
                "{}: {} · {} B",
                tr("Repository buckets", "Каталоги репозиториев"),
                inventory.repositories.len(),
                inventory.total_bytes
            ));
            for repo in inventory.repositories {
                ctx.step(&format!(
                    "{} · META {} · {}/{} · {} B",
                    repo.repo_alias,
                    repo.meta_generation
                        .map_or_else(|| "—".into(), |v| v.to_string()),
                    repo.cached_packages
                        .iter()
                        .filter(|p| p.local_archive_present)
                        .count(),
                    repo.cached_packages.len(),
                    repo.total_bytes
                ));
                for p in repo.cached_packages {
                    ctx.step(&format!(
                        "  {}/{}@{} · {} · {} B",
                        p.group,
                        p.name,
                        p.version,
                        if p.local_archive_present {
                            tr("cached", "в кэше")
                        } else {
                            tr("missing", "нет архива")
                        },
                        p.archive_bytes
                    ));
                }
            }
            Ok(())
        }
        SpotCacheCommand::Prune(args) => {
            let inventory = cache_ops::inspect_local_cache(settings)?;
            let selection = selection(&inventory, &args)?;
            ensure_confirmed(
                ctx,
                args.yes,
                tr(
                    "Delete the selected local Spot cache entries?",
                    "Удалить выбранные записи локального кэша Spot?",
                ),
            )?;
            let report = cache_ops::prune_cache_entries_checked(
                settings,
                &selection,
                &inventory.fingerprint,
            )?;
            if ctx.is_json() {
                ctx.emit_json(&report)
            } else {
                ctx.step(&format!(
                    "{}: {} · {} B",
                    tr("Files removed", "Удалено файлов"),
                    report.removed_files,
                    report.freed_bytes
                ));
                Ok(())
            }
        }
    }
}
fn selection(inv: &CacheInventory, args: &SpotCachePruneArgs) -> Result<CachePruneSelection> {
    anyhow::ensure!(
        args.all || !args.repos.is_empty(),
        "select --repo or explicitly pass --all"
    );
    let mut selection = CachePruneSelection {
        all: args.all,
        thumbnails_only: args.thumbnails_only,
        peers_only: args.peers_only,
        ..Default::default()
    };
    for id in &args.repos {
        let matches: Vec<_> = inv
            .repositories
            .iter()
            .filter(|r| &r.cache_id == id || &r.repo_alias == id || &r.repo_id == id)
            .collect();
        let first = matches
            .first()
            .ok_or_else(|| anyhow::anyhow!("cache repository not found"))?;
        anyhow::ensure!(
            matches.iter().all(|r| r.repo_id == first.repo_id),
            "ambiguous cached repository; select an exact cache ID"
        );
        if args.packages.is_empty() {
            selection
                .repos
                .extend(matches.iter().map(|r| r.cache_id.clone()));
            continue;
        }
        for coord in &args.packages {
            let rows: Vec<_> = matches
                .iter()
                .flat_map(|repo| {
                    repo.cached_packages
                        .iter()
                        .filter(|p| format!("{}/{}@{}", p.group, p.name, p.version) == *coord)
                        .map(|p| (*repo, p))
                })
                .collect();
            let (_, first) = rows
                .first()
                .ok_or_else(|| anyhow::anyhow!("package not in selected repository"))?;
            anyhow::ensure!(
                rows.iter()
                    .all(|(_, p)| p.content_sha256 == first.content_sha256),
                "package digest differs between cached snapshots; select an exact cache ID"
            );
            for (repo, p) in rows {
                selection.packages.push(PackageSelection {
                    repo_id: repo.cache_id.clone(),
                    group: p.group.clone(),
                    name: p.name.clone(),
                    version: p.version.clone(),
                    content_sha256: p.content_sha256.clone(),
                });
            }
        }
    }
    Ok(selection)
}
