#![deny(unsafe_code)]
use super::{DeletePreflight, PathBuf, UiLang, render::safe};

pub(super) fn dialog(
    paths: &[PathBuf],
    flight: &DeletePreflight,
    lang: UiLang,
) -> (&'static str, Vec<String>, String) {
    let ru = matches!(lang, UiLang::Ru);
    let title = if ru {
        "Удалить выбранное?"
    } else {
        "Delete selected entries?"
    };
    let base = paths
        .first()
        .and_then(|p| p.parent())
        .filter(|base| paths.iter().all(|p| p.parent() == Some(*base)));
    let display = |p: &PathBuf| {
        let short = base.and_then(|b| p.strip_prefix(b).ok()).unwrap_or(p);
        safe(&short.display().to_string())
    };
    let reasons = [
        (
            &flight.excluded_secrets,
            lang.tr("secret, not saved", "секрет, не сохраняется"),
        ),
        (
            &flight.excluded_too_large,
            lang.tr("too large, not saved", "слишком большой, не сохраняется"),
        ),
        (
            &flight.excluded_gitignored,
            lang.tr("gitignored, not saved", "в .gitignore, не сохраняется"),
        ),
    ];
    let mut items: Vec<_> = paths
        .iter()
        .take(3)
        .map(|p| {
            let name = display(p);
            if let Some((_, reason)) = reasons.iter().find(|(list, _)| list.contains(p)) {
                format!("{name} — {reason}")
            } else {
                name
            }
        })
        .collect();
    let summary = if flight.has_exclusions() {
        let n = flight.excluded_total();
        for (list, reason) in reasons {
            for p in list
                .iter()
                .filter(|p| !paths.iter().take(3).any(|q| q == *p))
                .take(6 - items.len())
            {
                items.push(format!("{} — {reason}", display(p)));
            }
        }
        if ru {
            format!("! Вне локальной истории: {n} — не вернуть")
        } else {
            format!("! Not saved to Local History: {n} — cannot undo")
        }
    } else {
        let n = flight.total_files;
        if n == 0 {
            lang.tr(
                "Nothing will be saved to Local History",
                "В локальную историю ничего не будет сохранено",
            )
            .into()
        } else if ru {
            let noun = match (n % 100, n % 10) {
                (11..=14, _) => "файлов",
                (_, 1) => "файл",
                (_, 2..=4) => "файла",
                _ => "файлов",
            };
            format!("Перед удалением сохраним в локальную историю: {n} {noun}")
        } else {
            format!(
                "Saved to Local History before deletion: {n} {}",
                if n == 1 { "file" } else { "files" }
            )
        }
    };
    (title, items, summary)
}
pub(super) fn aborted(lang: UiLang, e: String) -> anyhow::Error {
    match lang {
        UiLang::Ru => anyhow::anyhow!("Ошибка локальной истории; удаление отменено: {e}"),
        _ => anyhow::anyhow!("Local history capture failed; delete aborted: {e}"),
    }
}
pub(super) fn deleted(lang: UiLang, command: Option<String>) -> String {
    match (lang, command) {
        (UiLang::Ru, Some(cmd)) => format!("Удалено · Вернуть: {cmd}"),
        (_, Some(cmd)) => format!("Deleted · Recover: {cmd}"),
        (UiLang::Ru, None) => "Удалено (не сохранено в локальной истории)".into(),
        (_, None) => "Deleted (not saved to Local History)".into(),
    }
}
