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
    let mut items: Vec<_> = paths
        .iter()
        .take(3)
        .map(|p| safe(&p.display().to_string()))
        .collect();
    let summary = if flight.has_exclusions() {
        let n = flight.excluded_total();
        for (list, en, ru_label) in [
            (&flight.excluded_secrets, "secret", "секрет"),
            (&flight.excluded_too_large, "too large", "размер"),
            (&flight.excluded_gitignored, "ignored", "игнор"),
        ] {
            for p in list.iter().take(6 - items.len()) {
                let label = if ru { ru_label } else { en };
                let name = p.file_name().unwrap_or_default().to_string_lossy();
                items.push(format!("! {label}: {}", safe(&name)));
            }
        }
        if ru {
            format!("! Вне локальной истории: {n} — не вернуть")
        } else {
            format!("! Not saved to Local History: {n} — cannot undo")
        }
    } else {
        let n = paths.len();
        if ru {
            format!("Выбрано: {n}; до удаления — в локальную историю")
        } else {
            format!("{n} selected; save to Local History before delete")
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
