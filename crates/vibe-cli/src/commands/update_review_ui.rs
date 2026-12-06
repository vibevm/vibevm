//! Human-only review for global and project package updates.
use super::tg_i18n::{UiLang, current_lang};
use crate::output::{self, language::Table, prompts};
use anyhow::{Result, bail};
use std::collections::BTreeMap;
use vibe_core::manifest::{LockedPackage, SourceKind};

pub(crate) struct UpdateRow {
    pub package: String,
    pub installed: String,
    pub target: String,
    pub action: UpdateAction,
    pub source: String,
}
#[derive(Clone, Copy)]
pub(crate) enum UpdateAction {
    Upgrade,
    Downgrade,
    Refresh,
    Add,
    Remove,
}
impl UpdateAction {
    fn label(self, l: UiLang) -> &'static str {
        let (en, ru) = match self {
            Self::Upgrade => ("upgrade", "обновление"),
            Self::Downgrade => ("downgrade", "понижение"),
            Self::Refresh => ("refresh", "перекачка"),
            Self::Add => ("add", "добавление"),
            Self::Remove => ("remove", "удаление"),
        };
        l.tr(en, ru)
    }
}
/// Only display an alias, never a URL, filesystem path or credentials.
pub(crate) fn source(alias: Option<&str>, fallback: &str) -> String {
    alias
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 96
                && s.chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
        })
        .unwrap_or(fallback)
        .into()
}
pub(crate) fn refresh_target(version: &str, old: &str, new: &str) -> String {
    let short = |h: &str| {
        let hex = h.trim_start_matches("sha256:");
        if hex.bytes().all(|b| b.is_ascii_hexdigit()) && !hex.is_empty() {
            format!("sha256:{}", &hex[..12.min(hex.len())])
        } else {
            "—".into()
        }
    };
    format!("{version} ({} → {})", short(old), short(new))
}
pub(crate) fn held_note(held: &[String], l: UiLang) -> String {
    format!(
        "{}: {}",
        l.tr("Held (skipped)", "Отложены (пропущены)"),
        held.join(", ")
    )
}
pub(crate) fn render_table(rows: &[UpdateRow], held: &[String], l: UiLang) -> String {
    let mut table = Table::new(
        [
            l.tr("Package", "Пакет"),
            l.tr("Installed", "Было"),
            l.tr("Target", "Станет"),
            l.tr("Action", "Действие"),
            l.tr("Source", "Источник"),
        ]
        .map(String::from)
        .into(),
    );
    for r in rows {
        table = table.row(vec![
            r.package.clone(),
            r.installed.clone(),
            r.target.clone(),
            r.action.label(l).into(),
            source(Some(&r.source), "—"),
        ]);
    }
    let mut s = table.render();
    if !held.is_empty() {
        s.push('\n');
        s.push_str(&held_note(held, l));
    }
    s
}
pub(crate) fn confirm_updates(
    ctx: &output::Context,
    assume_yes: bool,
    rows: &[UpdateRow],
    held: &[String],
) -> Result<bool> {
    if ctx.is_json() {
        return Ok(ctx.legacy_json_consent(assume_yes, "vibe update"));
    }
    let l = current_lang();
    if !rows.is_empty() {
        ctx.block(&render_table(rows, held, l));
    }
    if ctx.explicit_consent(assume_yes) {
        return Ok(true);
    }
    if !console::user_attended() {
        bail!("{}",l.tr("no TTY available for confirmation; re-run with `--assume-yes` to update non-interactively","Для подтверждения нужен терминал; используйте `--assume-yes` для обновления без запроса"));
    }
    let choices = prompts::named(&[
        l.tr("Yes, update", "Да, обновить"),
        l.tr("No, cancel", "Нет, отменить"),
    ]);
    Ok(ctx.with_terminal_released(|| {
        prompts::choose_opt_interruptible(
            l.tr("Apply these updates?", "Применить эти обновления?"),
            &choices,
            0,
        )
    })? == Some(0))
}

pub(crate) fn project_rows(old: &[LockedPackage], new: &[LockedPackage]) -> Vec<UpdateRow> {
    let mut pairs = BTreeMap::new();
    for p in old {
        pairs
            .entry(format!("{}/{}", p.group, p.name))
            .or_insert((None, None))
            .0 = Some(p);
    }
    for p in new {
        pairs
            .entry(format!("{}/{}", p.group, p.name))
            .or_insert((None, None))
            .1 = Some(p);
    }
    pairs
        .into_iter()
        .filter_map(|(package, (before, after))| {
            let row = after.or(before)?;
            let action = match (before, after) {
                (None, Some(_)) => UpdateAction::Add,
                (Some(_), None) => UpdateAction::Remove,
                (Some(a), Some(b)) if a.version < b.version => UpdateAction::Upgrade,
                (Some(a), Some(b)) if a.version > b.version => UpdateAction::Downgrade,
                (Some(a), Some(b)) if a.content_hash != b.content_hash => UpdateAction::Refresh,
                _ => return None,
            };
            let target = match (before, after, action) {
                (Some(a), Some(b), UpdateAction::Refresh) => refresh_target(
                    &b.version.to_string(),
                    a.content_hash.as_str(),
                    b.content_hash.as_str(),
                ),
                (_, Some(b), _) => b.version.to_string(),
                _ => "—".into(),
            };
            Some(UpdateRow {
                package,
                installed: before.map_or_else(|| "—".into(), |p| p.version.to_string()),
                target,
                action,
                source: source(
                    row.registry.as_deref(),
                    match row.source_kind {
                        Some(SourceKind::Git) => "git",
                        Some(SourceKind::Path | SourceKind::Local | SourceKind::Embedded) => {
                            "local"
                        }
                        _ => "—",
                    },
                ),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bilingual_tables_show_actions_and_hide_unsafe_sources() {
        let rows: Vec<_> = [
            UpdateAction::Upgrade,
            UpdateAction::Downgrade,
            UpdateAction::Refresh,
            UpdateAction::Add,
            UpdateAction::Remove,
        ]
        .into_iter()
        .map(|action| UpdateRow {
            package: "demo/tool".into(),
            installed: "1".into(),
            target: "2".into(),
            action,
            source: "https://secret@host/+invite".into(),
        })
        .collect();
        for lang in [UiLang::En, UiLang::Ru] {
            let table = render_table(&rows, &["demo/held".into()], lang);
            for word in [
                lang.tr("Package", "Пакет"),
                lang.tr("Source", "Источник"),
                "demo/held",
            ] {
                assert!(table.contains(word), "{table}");
            }
            for r in &rows {
                assert!(table.contains(r.action.label(lang)), "{table}");
            }
            assert!(table.contains('│') || table.contains('|'));
            assert!(
                !table.contains("secret") && !table.contains("invite") && !table.contains('\x1b')
            );
        }
        assert_eq!(
            refresh_target("1", "sha256:0123456789abcdef", "sha256:fedcba9876543210"),
            "1 (sha256:0123456789ab → sha256:fedcba987654)"
        );
    }
}
