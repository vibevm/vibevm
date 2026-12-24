#![deny(unsafe_code)]
use super::{
    agents_search::Identity,
    search_everywhere::{Category, Item, Target},
};
/// Keep slot and ring provenance separate from the text sent to Message.
pub(super) fn clip(id: Option<Identity>, slot: Option<char>, text: String) -> Item {
    Item {
        category: Category::Clip,
        subtitle: slot.map(|c| format!("[{c}]")).unwrap_or_default(),
        target: id.map(Target::Agent).unwrap_or(Target::Action(
            super::search_everywhere::Action::Open(super::Screen::Agents),
        )),
        title: text,
        aliases: vec![],
    }
}
#[test]
fn menu_and_visible_union() {
    use super::search_everywhere::SearchState;
    use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let mut s = SearchState::default();
    s.content.clips.push(clip(None, Some('a'), "ς".into()));
    s.content.visible = vec![("a".into(), "Σ".into()), ("b".into(), "σ".into())];
    s.open(super::Screen::Agents, false, vec![]);
    for k in [
        KeyCode::Char('σ'),
        KeyCode::Right,
        KeyCode::Up,
        KeyCode::Enter,
    ] {
        s.handle(KeyEvent::new(k, KeyModifiers::NONE));
    }
    assert_eq!(s.content.message.unwrap().title, "ς");
    assert_eq!(s.content.highlights.len(), 2);
}
