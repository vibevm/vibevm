//! Read-only CLI projection of the global contributor workspace.
use std::io::{self, IsTerminal};

use anyhow::Result;
use serde::Serialize;

use super::tg_i18n::tr;
use super::workspace_tui::tui_store::contrib::ContribStore;
use super::workspace_tui::{self, Screen, tui_store::TuiStoreLayout};
use crate::output;

/// The TUI owns the terminal only when both streams can serve an operator.
pub(crate) fn run(ctx: &output::Context, offline: bool) -> Result<()> {
    if console::user_attended()
        && io::stdin().is_terminal()
        && !ctx.is_json()
        && !ctx.is_quiet()
        && !ctx.is_plain()
        && !ctx.is_unattended()
    {
        return workspace_tui::run(Screen::Contribute, None, offline);
    }
    let store = TuiStoreLayout::discover()
        .as_ref()
        .map(ContribStore::load)
        .unwrap_or_default();
    let summary = Summary::from(&store);
    if ctx.is_json() {
        ctx.emit_json(&summary)?;
    } else if !ctx.is_quiet() {
        ctx.heading(tr("Contribute", "Контрибьютор"));
        ctx.step(&format!(
            "{}: {} · {}: {}",
            tr("Areas", "Области"),
            summary.areas.len(),
            tr("Managed packages", "Пакеты"),
            summary.managed_packages.len(),
        ));
        for area in &summary.areas {
            ctx.step(&format!(
                "{}{} ({}) · {}: {}/{}",
                if area.is_default { "* " } else { "" },
                area.name,
                area.id,
                tr("Staged", "Выбрано"),
                area.staged_count,
                area.package_ids.len(),
            ));
        }
        if summary.managed_packages.is_empty() {
            ctx.step(tr("No managed packages.", "Нет управляемых пакетов."));
        }
        for package in &summary.managed_packages {
            ctx.step(&format!(
                "[{}] {} · {}",
                if package.staged { "x" } else { " " },
                package.id,
                package.path,
            ));
        }
    }
    Ok(())
}

/// Deliberately exclude publish settings and arbitrary persisted fields.
#[derive(Serialize)]
struct Summary<'a> {
    schema: u32,
    default_area_id: &'a str,
    areas: Vec<AreaSummary<'a>>,
    managed_packages: Vec<PackageSummary<'a>>,
}

#[derive(Serialize)]
struct AreaSummary<'a> {
    id: &'a str,
    name: &'a str,
    is_default: bool,
    package_ids: &'a [String],
    staged_count: usize,
}

#[derive(Serialize)]
struct PackageSummary<'a> {
    id: &'a str,
    path: &'a str,
    staged: bool,
}

impl<'a> From<&'a ContribStore> for Summary<'a> {
    fn from(store: &'a ContribStore) -> Self {
        Self {
            schema: 1,
            default_area_id: &store.default_area_id,
            areas: store
                .areas
                .iter()
                .map(|area| AreaSummary {
                    id: &area.id,
                    name: &area.name,
                    is_default: area.id == store.default_area_id,
                    package_ids: &area.package_ids,
                    staged_count: store
                        .managed_packages
                        .iter()
                        .filter(|package| store.is_staged_in(&area.id, &package.id))
                        .count(),
                })
                .collect(),
            managed_packages: store
                .managed_packages
                .iter()
                .map(|package| PackageSummary {
                    id: &package.id,
                    path: &package.path,
                    staged: store.is_staged_in(&store.default_area_id, &package.id),
                })
                .collect(),
        }
    }
}
