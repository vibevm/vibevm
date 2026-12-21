#![deny(unsafe_code)]
use super::super::change_lane::ReviewState;
use super::*;

pub(crate) fn review_groups(lang: UiLang, state: ReviewState) -> Vec<Group> {
    let t = |en, ru| tr(lang, en, ru);
    let navigation =
        commands!("editor.shell"; 'P':"review.prev", 'N':"review.next", 'H':"review.popup");
    let mut change = commands!("editor.shell"; 'A':"review.accept", 'R':"review.reject", 'D':"review.accept.next", 'U':"review.unstage", 'B':"review.restore");
    let mut file = commands!("editor.shell"; 'Y':"review.accept.all", 'X':"review.reject.all");
    if state.changelists {
        file.push(command(
            'M',
            "action://vibe.editor.shell/review.move-changelist",
        ));
    }
    for c in change.iter_mut().chain(&mut file) {
        let reason = if !state.has_changes {
            Some(t("No changes", "Нет изменений"))
        } else if !state.indexable && !c.action.ends_with("/review.restore") {
            Some(t("Requires HEAD or Index", "Нужна база HEAD или индекс"))
        } else {
            None
        };
        c.disabled_reason = reason.map(str::to_owned);
    }
    vec![
        group(t("Navigation", "Переход"), navigation),
        group(t("Change", "Правка"), change),
        group(t("File", "Файл"), file),
    ]
}

#[test]
fn review_groups_gate_mutations_and_list_visibility() {
    let empty = review_groups(UiLang::En, ReviewState::default());
    assert!(
        empty[1..]
            .iter()
            .flat_map(|g| &g.commands)
            .all(|c| c.disabled_reason.is_some())
    );
    assert_eq!(empty[2].commands.len(), 2);
    let mut state = ReviewState {
        has_changes: true,
        indexable: false,
        changelists: true,
    };
    let other = review_groups(UiLang::Ru, state);
    assert_eq!(other[1].label, "Правка");
    assert!(
        other[2].commands[2]
            .action
            .ends_with("/review.move-changelist")
    );
    for c in other[1..].iter().flat_map(|g| &g.commands) {
        assert_eq!(
            c.disabled_reason.is_none(),
            c.action.ends_with("/review.restore")
        );
    }
    state.indexable = true;
    let mut tips = std::collections::HashSet::new();
    for c in review_groups(UiLang::Ru, state)
        .iter()
        .flat_map(|g| &g.commands)
    {
        assert!(c.disabled_reason.is_none());
        assert!(tips.insert(c.keytip.ru));
    }
    assert_eq!(tip('R').ru, 'К');
}
