//! Project install's explicit same-version refresh and its non-mutating drift notice.
use crate::{cli::InstallArgs, commands::tg_i18n::UiLang, output::Context};
use std::collections::BTreeSet;
use vibe_core::{PackageRef, manifest::LockedPackage};
use vibe_package_source::InstallResolver;

pub(crate) fn warn(ctx: &Context, row: &LockedPackage, new_hash: &str, command: &str) {
    let short = |s: &str| {
        format!(
            "sha256:{}",
            s.trim_start_matches("sha256:")
                .chars()
                .take(12)
                .collect::<String>()
        )
    };
    let change = format!("{} → {}", short(row.content_hash.as_str()), short(new_hash));
    let coord = format!("{}/{}@{}", row.group, row.name, row.version);
    let note = match crate::commands::tg_i18n::current_lang() {
        UiLang::En => format!(
            "{coord}: upstream content changed ({change}). Keeping the locked bytes. To refresh, run `{command}`."
        ),
        UiLang::Ru => format!(
            "{coord}: содержимое источника изменилось ({change}). Сохранена зафиксированная копия. Чтобы обновить её, выполните `{command}`."
        ),
    };
    ctx.diagnostic(&note);
}

pub(super) fn configure(
    ctx: &Context,
    args: &InstallArgs,
    rows: &[LockedPackage],
    resolver: InstallResolver,
    offline: bool,
) -> InstallResolver {
    // Direct message links and explicit source declarations retain their own pin semantics.
    if offline || args.git.is_some() || args.message_pin.is_some() || rows.is_empty() {
        return resolver;
    }
    let requests: Vec<_> = args
        .packages
        .iter()
        .filter_map(|s| PackageRef::parse(s).ok())
        .collect();
    let mut refresh = BTreeSet::new();
    for row in rows {
        let targeted = args.packages.is_empty()
            || requests.iter().any(|r| {
                r.name == row.name
                    && r.version.matches(&row.version)
                    && match &r.group {
                        Some(g) => g == &row.group,
                        None => rows.iter().filter(|other| other.name == r.name).count() == 1,
                    }
            });
        if !targeted {
            continue;
        }
        let key = format!("{}/{}", row.group, row.name);
        if args.refresh {
            refresh.insert(key);
        } else if let Ok(Some(hash)) = resolver.inspect_locked_drift(row) {
            warn(ctx, row, &hash, &format!("vibe install {key} --refresh"));
        }
    }
    if refresh.is_empty() {
        resolver
    } else {
        resolver.with_refresh_locked_for(&refresh)
    }
}

/// Leave republished coordinates in strict replay while letting other versions advance.
pub(super) fn whole(
    ctx: &Context,
    args: &InstallArgs,
    manifest: &vibe_core::manifest::Manifest,
    rows: &[LockedPackage],
    resolver: InstallResolver,
) -> anyhow::Result<InstallResolver> {
    if args.refresh {
        return Ok(resolver.with_locked_updates().with_refresh_store(true));
    }
    let multi = match &resolver {
        InstallResolver::Multi(m, _)
        | InstallResolver::LockedLocal { held: m, .. }
        | InstallResolver::Embedded {
            declared: Some(m), ..
        } => Some(m),
        _ => None,
    };
    let mut moves = Vec::new();
    for row in rows {
        let key = format!("{}/{}", row.group, row.name);
        if let Ok(Some(hash)) = resolver.inspect_locked_drift(row)
            && let Some(m) = multi
        {
            let requirement = manifest
                .requires
                .packages
                .iter()
                .find(|r| r.group.as_ref() == Some(&row.group) && r.name == row.name);
            let newer = m
                .locked_upstream_versions(row)?
                .iter()
                .any(|v| v > &row.version && requirement.is_none_or(|r| r.version.matches(v)));
            if !newer {
                warn(ctx, row, &hash, "vibe update --all --refresh");
                continue;
            }
        }
        moves.push(key);
    }
    Ok(resolver.with_locked_updates_for(&moves))
}
