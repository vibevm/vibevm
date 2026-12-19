#![deny(unsafe_code)]
use super::*;

pub(super) fn localized_place(text: &str, l: UiLang) -> String {
    if matches!(l, UiLang::Ru) {
        for (en, ru) in [
            ("open in ", "открыть в "),
            ("remote (", "на сервере ("),
            ("shelved", "отложена"),
            ("deferred", "отложена"),
            ("missing", "нет"),
            ("active", "активная"),
        ] {
            if let Some(rest) = text.strip_prefix(en) {
                return format!("{ru}{rest}");
            }
        }
    }
    text.into()
}
pub(super) fn localized_shelf(text: &str, l: UiLang) -> String {
    if matches!(l, UiLang::Ru) {
        text.replace("modified files", "изменённых файлов")
            .replace("modified file", "изменённый файл")
            .replace("uncommitted changes", "незакоммиченные изменения")
            .replace("files", "файлов")
            .replace("shelf", "полка")
    } else {
        text.into()
    }
}
pub(super) fn delete_summary(n: &vibe_wt::BranchTreeNode, l: UiLang) -> Vec<String> {
    let target = n
        .merge_target
        .as_deref()
        .map(vibe_wt::family::display_branch_name)
        .unwrap_or(l.tr("target", "целевую ветку"));
    let ahead = n.ahead_of_target;
    let commits = if matches!(l, UiLang::Ru) {
        format!("Не слито в {target}: {ahead}")
    } else {
        match ahead {
            0 => format!("No unmerged commits ahead of {target}"),
            1 => format!("1 commit is not merged into {target}"),
            k => format!("{k} commits are not merged into {target}"),
        }
    };
    let shelf = if n.has_shelf {
        let details = localized_shelf(
            n.shelf_summary.as_deref().unwrap_or("uncommitted changes"),
            l,
        );
        if matches!(l, UiLang::Ru) {
            format!("Полка также будет удалена: {details}")
        } else {
            format!("Shelf: {details} will be deleted too")
        }
    } else {
        l.tr("No shelved changes", "Нет отложенных изменений")
            .into()
    };
    vec![localized_place(&n.where_label, l), commits, shelf]
}
