//! Telegram terminal questions share the normal CLI selector. No is the default for consent.
use super::tg_i18n::tr;
use std::io::{self, IsTerminal};
pub(super) fn interactive() -> bool {
    io::stdin().is_terminal() && console::Term::stderr().is_term()
}
pub(super) fn choose(prompt: &str, labels: &[&str], default: usize) -> Option<usize> {
    super::tg_progress::input(|| {
        let rows = labels
            .iter()
            .map(|name| vibe_app::Choice {
                name: (*name).into(),
                ..Default::default()
            })
            .collect::<Vec<_>>();
        crate::output::prompts::choose_opt_interruptible(prompt, &rows, default)
            .ok()
            .flatten()
    })
}
pub(super) fn confirm(prompt: &str) -> bool {
    choose(prompt, &[tr("Yes", "Да"), tr("No", "Нет")], 1) == Some(0)
}
