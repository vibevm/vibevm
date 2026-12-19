#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;

use modals::History::{self, *};

#[derive(Clone, Copy)]
enum Action {
    Key(K),
    Op(History),
}
use Action::*;

// Headers are decorations, never selectable entries.
fn actions(
    s: &LogScreenState,
    l: UiLang,
) -> Vec<(&'static str, &'static str, &'static str, Action)> {
    let mut list = vec![
        (
            l.tr("View", "Вид"),
            l.tr("View commit diff", "Изменения коммита"),
            "F3",
            Key(K::F(3)),
        ),
        (
            "",
            l.tr("Copy hash", "Копировать хеш"),
            "y",
            Key(K::Char('y')),
        ),
        (
            "",
            l.tr("Compare with working tree", "Сравнить с рабочим деревом"),
            "",
            Op(Working),
        ),
        (
            "",
            l.tr(
                "Compare 2 selected commits",
                "Сравнить 2 отмеченных коммита",
            ),
            "",
            Op(Compare),
        ),
        (
            l.tr("Tags", "Теги"),
            l.tr("Create tag", "Создать тег"),
            "t",
            Key(K::Char('t')),
        ),
        (
            "",
            l.tr("Delete tag (Branches)", "Удалить тег (Ветки)"),
            "F8",
            Key(K::F(8)),
        ),
        (
            l.tr("History", "История"),
            l.tr("Cherry-pick", "Перенести коммиты"),
            "c",
            Op(Cherry),
        ),
        ("", l.tr("Revert", "Обратный коммит"), "", Op(Revert)),
        (
            "",
            l.tr("Reset branch here...", "Сбросить ветку сюда..."),
            "x",
            Op(Reset),
        ),
        (
            "",
            l.tr("Reword commit", "Изменить сообщение коммита"),
            "",
            Op(Reword),
        ),
        (
            "",
            l.tr("Squash selected commits", "Объединить отмеченные коммиты"),
            "",
            Op(Squash),
        ),
        ("", l.tr("Drop commit", "Удалить коммит"), "F8", Op(Drop)),
        (
            "",
            l.tr(
                "Interactive rebase from here...",
                "Интерактивное перебазирование отсюда...",
            ),
            "",
            Op(Interactive),
        ),
    ];
    if let Some(state) = &s.rebase_state {
        if rebase_modal::halted(state) {
            list.push((
                "",
                l.tr("Continue rebase", "Продолжить перебазирование"),
                "",
                Op(Continue),
            ));
            list.push((
                "",
                l.tr("Abort rebase", "Прервать перебазирование"),
                "",
                Op(Abort),
            ));
        } else {
            list.insert(
                0,
                (
                    "",
                    l.tr("Recover rebase", "Восстановить перебазирование"),
                    "",
                    Op(Recover),
                ),
            );
        }
    }
    list.extend([
        (
            l.tr("Remote", "Сеть"),
            l.tr("Fetch", "Получить"),
            "",
            Op(Fetch),
        ),
        (
            "",
            l.tr("Pull (merge)", "Получить и слить"),
            "",
            Op(PullMerge),
        ),
        (
            "",
            l.tr("Pull (rebase)", "Получить и перебазировать"),
            "",
            Op(PullRebase),
        ),
        (
            "",
            l.tr("Push...", "Отправить..."),
            if s.ctrl_shift_k { "Ctrl+Shift+K" } else { "" },
            Op(Push),
        ),
    ]);
    list
}
pub(super) fn initial(s: &LogScreenState, l: UiLang) -> usize {
    if s.rebase_state
        .as_ref()
        .is_some_and(|st| !rebase_modal::halted(st))
    {
        return 0;
    }
    actions(s, l)
        .iter()
        .position(|a| matches!(a.3, Key(K::Char('t'))))
        .unwrap_or_default()
}
pub(super) fn key(
    s: &mut LogScreenState,
    i: &mut usize,
    k: KeyEvent,
    selector: bool,
    l: UiLang,
) -> bool {
    if k.modifiers != M::NONE {
        return false;
    }
    let list = actions(s, l);
    if k.code != K::Enter {
        *i = input::moved(*i, k.code, 5, list.len());
        return false;
    }
    match list.get(*i).map(|a| a.3) {
        Some(Op(a)) => s.history(a, selector),
        Some(Key(K::F(8))) if s.focus != Pane::Branches => {
            s.say("Select a tag in Branches", "Выберите тег в панели веток")
        }
        Some(Key(code)) => {
            s.action(code, M::NONE, selector, l);
        }
        None => {}
    }
    true
}
pub(super) fn items(s: &LogScreenState, l: UiLang) -> Vec<(&'static str, String, String, bool)> {
    actions(s, l)
        .into_iter()
        .map(|(section, label, key, action)| {
            let danger = matches!(
                action,
                Key(K::F(8)) | Op(Reset | Drop | Squash | Reword | Interactive | Abort)
            );
            let key = if matches!(action, Key(K::F(8))) {
                s.keys.label("vibe.log.branches", "delete", key)
            } else {
                s.log_label(key)
            };
            (section, label.replace("...", "…"), key, danger)
        })
        .collect()
}
