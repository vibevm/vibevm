//! The human search answer: measured hits, issued short names and registries.
#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-index/PROP-005#root");

use anyhow::Result;

use super::report::{HitRow, SearchReport};
use crate::commands::tg_i18n::{UiLang, current_lang};
use crate::output;
use crate::output::language::{
    Block, Cell, Glyph, List, Meta, Role, Row, cut, hint, rule_at, rule_width, viewport,
};

/// Print the human answer without changing the indexless install guidance.
pub(super) fn render(ctx: &output::Context, report: &SearchReport) -> Result<()> {
    let l = current_lang();
    if report.hits.is_empty() && report.registries_searched.is_empty() {
        let registries = registries(report, viewport(), rule_width(), l);
        if !registries.is_empty() {
            ctx.block(&registries);
        }
        ctx.summary(l.tr(
            "(no registry has VIBEVM_INDEX_URL_<R> configured; search returns empty.\n\
             To install a known package, run `vibe install <group>/<name>` directly —\n\
             install resolves through `[[registry]]` over git and does not need an\n\
             index. The index is a discovery optimisation, not a runtime dependency.\n\
             See docs/commands/search.md for setting up an index server.)", "Ничего не найдено. Проверьте настройки реестров и доступность индекса. Известный пакет можно установить напрямую: `vibe install <group>/<name>`. Настройка сервера индекса описана в docs/commands/search.md."));
        return Ok(());
    }
    ctx.block(&view_in(report, viewport(), rule_width(), l));
    Ok(())
}

/// The search answer at a fixed viewport.
///
/// Results retain kind, qualified name, version and registry provenance.
/// Separate measured sections explain issued short names and registry failures;
/// descriptions and remedies remain child rows under the corresponding result.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-067#list")]
fn view_in(report: &SearchReport, width: usize, rule: usize, l: UiLang) -> String {
    let mut parts = Vec::new();
    if report.hits.is_empty() {
        if !report.registries_searched.is_empty() {
            parts.push(
                Block::new(
                    Glyph::Skipped,
                    format!(
                        "{} {}",
                        l.tr("no package matches", "Ничего не найдено по запросу"),
                        report.query
                    ),
                )
                .with_meta(vec![Meta::note(format!(
                    "{} {}",
                    l.tr("searched", "Проверены реестры:"),
                    report.registries_searched.join(" · ")
                ))])
                .render_at(width),
            );
        }
    } else {
        let rows = report.hits.iter().map(|hit| {
            let mut meta = vec![
                Meta::note(&hit.registry),
                Meta::note(format!("{} {}", l.tr("score", "оценка:"), hit.score)),
            ];
            if hit.source == "provider" {
                meta.push(Meta::State("provider".into()));
            } else if hit.source != "index" {
                meta.push(Meta::State(
                    l.tr(
                        "full-scan",
                        if hit.source == "spot" {
                            "Spot"
                        } else {
                            "полный поиск"
                        },
                    )
                    .into(),
                ));
            }
            let mut row = Row::new(vec![
                Cell::text(&hit.kind),
                Cell::new(qualified(hit), Role::Accent),
                Cell::text(hit.latest_stable.as_deref().unwrap_or("-")),
            ])
            .meta(meta);
            if let Some(description) = hit.description.as_deref().filter(|text| !text.is_empty()) {
                row = row.child(cut(description, width.saturating_sub(10)));
            }
            row
        });
        let right = if l == UiLang::Ru {
            format!(
                "Найдено: {} · реестров: {}",
                report.hits.len(),
                report.registries_searched.len()
            )
        } else {
            format!(
                "{} · {} searched",
                count(report.hits.len(), "hit", "hits"),
                count(report.registries_searched.len(), "registry", "registries")
            )
        };
        let mut hits = format!(
            "{}\n{}\n{}",
            heading(
                &format!("{} {}", l.tr("search", "Результаты поиска:"), report.query),
                Some(&right),
                width,
                rule
            ),
            List::new(rows.collect())
                .meta_column()
                .children_under(1)
                .render_at(width),
            hint_line(
                &format!(
                    "{} {}",
                    l.tr("searched", "Проверены реестры:"),
                    report.registries_searched.join(" · ")
                ),
                width
            )
        );
        if !report.registries_full_scanned.is_empty() {
            hits.push('\n');
            hits.push_str(&hint_line(
                &format!(
                    "{} {}",
                    l.tr("full-scanned", "Полный поиск:"),
                    report.registries_full_scanned.join(" · ")
                ),
                width,
            ));
        }
        parts.push(hits);
    }
    let rows: Vec<_> = report
        .hits
        .iter()
        .filter(|hit| !hit.short_names.is_empty())
        .map(|hit| {
            Row::new(vec![
                Cell::new(hit.short_names.join(", "), Role::Accent),
                Cell::text(qualified(hit)),
            ])
            .meta(vec![Meta::note(&hit.registry)])
        })
        .collect();
    if !rows.is_empty() {
        parts.push(format!(
            "{}\n{}\n{}",
            heading(l.tr("short names", "Короткие имена"), None, width, rule),
            List::new(rows).render_at(width),
            hint_line(
                l.tr(
                    "type these bare; every other hit needs its group/name",
                    "Эти имена можно вводить без группы; для остальных укажите group/name"
                ),
                width
            )
        ));
    }
    let registries = registries(report, width, rule, l);
    if !registries.is_empty() {
        parts.push(registries);
    }
    bounded(&parts.join("\n\n"), width)
}

fn registries(report: &SearchReport, width: usize, rule: usize, l: UiLang) -> String {
    let mut rows = Vec::new();
    for registry in &report.registries_unreachable {
        rows.push(
            Row::new(vec![
                Cell::text(&registry.name),
                Cell::text(l.tr("unreachable", "недоступен")),
            ])
            .glyph(Glyph::Failed, Role::Alert)
            .child(cut(&registry.reason, width.saturating_sub(6))),
        );
    }
    for registry in &report.registries_policy_skipped {
        rows.push(
            Row::new(vec![
                Cell::text(&registry.name),
                Cell::text(l.tr(
                    "skipped by source policy",
                    "пропущен по политике источников",
                )),
            ])
            .glyph(Glyph::Skipped, Role::Dim)
            .child(cut(&registry.reason, width.saturating_sub(6))),
        );
    }
    for registry in &report.registries_full_scan_unsupported {
        rows.push(
            Row::new(vec![
                Cell::text(&registry.name),
                Cell::text(l.tr("full scan unsupported", "полный поиск не поддерживается")),
            ])
            .glyph(Glyph::Skipped, Role::Dim)
            .child(cut(&registry.reason, width.saturating_sub(6))),
        );
    }
    for name in &report.registries_unconfigured {
        rows.push(
            Row::new(vec![
                Cell::text(name),
                Cell::text(l.tr("no index URL", "не задан адрес индекса")),
            ])
            .glyph(Glyph::Skipped, Role::Dim)
            .child(cut(
                l.tr(
                    "set VIBEVM_INDEX_URL_<R> to search it",
                    "для поиска задайте VIBEVM_INDEX_URL_<R>",
                ),
                width.saturating_sub(6),
            )),
        );
    }
    if rows.is_empty() {
        return String::new();
    }
    bounded(
        &format!(
            "{}\n{}",
            heading(l.tr("registries", "Реестры"), None, width, rule),
            List::new(rows).render_at(width)
        ),
        width,
    )
}

// The shared rule reserves at least four fill cells. Budget labels before
// calling it so even wide Unicode queries leave room for those cells.
fn heading(label: &str, right: Option<&str>, width: usize, rule: usize) -> String {
    let width = width.min(rule);
    if width < 8 {
        return cut(&rule_at(label, right, width), width);
    }
    let right = right.filter(|right| {
        console::measure_text_width(label) + console::measure_text_width(right) < width - 8
    });
    let budget = width - 8 - right.map_or(0, |text| console::measure_text_width(text) + 1);
    rule_at(&cut(label, budget), right, width)
}

fn bounded(text: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    text.lines()
        .map(|line| cut(line, width))
        .collect::<Vec<_>>()
        .join("\n")
}

fn hint_line(text: &str, width: usize) -> String {
    cut(&format!("  {}", hint(text)), width)
}

fn qualified(hit: &HitRow) -> String {
    match &hit.group {
        Some(group) => format!("{group}/{}", hit.name),
        None => hit.name.clone(),
    }
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

#[cfg(test)]
#[path = "human/tests.rs"]
mod tests;
