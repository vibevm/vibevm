#![deny(unsafe_code)]
use super::*;
#[cfg(test)]
#[test]
fn ru_t0_log_and_clip_footer_uses_vpravo_without_english_right() {
    use crate::commands::{
        tg_i18n::UiLang,
        tree::tui::theme::{PaletteName, Theme, Tier},
    };
    use ratatui_core::{buffer::Buffer, layout::Rect};
    let mut state = SearchState::default();
    let id = super::super::agents_search::Identity {
        host: "local".into(),
        worktree: "wt".into(),
        group: "g".into(),
        tab: "t".into(),
        agent: "a1".into(),
        session: None,
    };
    state
        .content
        .logs
        .push(super::super::search_log::log(id, "s1", 1, "search".into()));
    state
        .content
        .clips
        .push(super::super::search_clip::clip(None, None, "search".into()));
    state.open(Screen::Agents, false, vec![]);
    for ch in "search".chars() {
        state.handle(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
    }
    let t0 = Theme::new(PaletteName::RosePine, Tier::T0);
    let draw = |state: &SearchState, lang| {
        let mut buf = Buffer::empty(Rect::new(0, 0, 120, 36));
        super::super::search_render::draw(buf.area, &mut buf, state, &t0, lang);
        buf.content.iter().map(|c| c.symbol()).collect::<String>()
    };
    for cat in [Category::Log, Category::Clip] {
        state.mouse_tab(state.tabs.iter().position(|t| *t == Some(cat)).unwrap());
        let ru = draw(&state, UiLang::Ru);
        assert!(
            ru.contains("Вправо - действия") && !ru.contains("Right:"),
            "{ru}"
        );
        assert!(draw(&state, UiLang::En).contains("Right: actions"));
    }
}

#[test]
fn stale_enter_is_inert_even_in_menu() {
    let mut state = SearchState::default();
    let item = |v: &str| Item {
        title: v.into(),
        subtitle: String::new(),
        aliases: vec![],
        category: Category::Tree,
        target: Target::Tree(v.into()),
    };
    state.open(Screen::Tree, true, vec![item("a")]);
    let enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
    state.query_seq += 1;
    assert!(matches!(state.handle(enter), SearchOutcome::Changed));
    state.refresh();
    state.query.push_str("b");
    state.content.menu = Some(0);
    assert!(matches!(state.handle(enter), SearchOutcome::Changed));
    state.query.clear();
    state.refresh();
    state.replace_items(vec![item("b")]);
    assert!(matches!(state.handle(enter), SearchOutcome::Changed));
    assert!(matches!(
        state.handle(enter),
        SearchOutcome::Selected { .. }
    ));
}
