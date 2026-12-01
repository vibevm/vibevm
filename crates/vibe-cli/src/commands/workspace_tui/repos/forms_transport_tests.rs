use super::*;
use crate::commands::tree::tui::ui::hit_map::{HitMap, HitTarget};

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}
fn field(form: &Form, id: &str) -> usize {
    form.fields.iter().position(|f| f.id == id).unwrap()
}
fn fill(form: &mut Form, id: &str, text: &str, lang: UiLang) {
    form.focus = field(form, id);
    for c in text.chars() {
        assert!(matches!(
            form.handle(key(KeyCode::Char(c)), lang),
            FormEvent::Keep
        ));
    }
    assert!(matches!(
        form.handle(key(KeyCode::Enter), lang),
        FormEvent::Keep
    ));
}

#[test]
fn torrent_tracker_text_capture_requires_explicit_ok_and_hidden_tracker_is_omitted() {
    for lang in [UiLang::En, UiLang::Ru] {
        let mut form = Form::new(ActionKind::CreateSpot, ActionTarget::default(), lang);
        fill(&mut form, "alias", "demo", lang);
        fill(&mut form, "title", "Demo", lang);
        let tracker = field(&form, "tracker");
        assert!(!form.field_visible(&form.fields[tracker]));
        form.focus = field(&form, "data_transport");
        form.handle(key(KeyCode::Right), lang);
        assert!(form.field_visible(&form.fields[tracker]));
        fill(&mut form, "tracker", "udp://127.0.0.1:7070/announce", lang);
        assert_eq!(
            form.fields[tracker].value(),
            "udp://127.0.0.1:7070/announce"
        );
        form.focus = form.fields.len();
        let FormEvent::Submit(action) = form.handle(key(KeyCode::Enter), lang) else {
            panic!("explicit OK must submit");
        };
        assert_eq!(action.parts().1.values["data_transport"], "torrent");
        assert_eq!(
            action.parts().1.values["tracker"],
            "udp://127.0.0.1:7070/announce"
        );
        form.focus = field(&form, "data_transport");
        form.handle(key(KeyCode::Left), lang);
        form.handle(key(KeyCode::Down), lang);
        assert_ne!(form.focus, tracker);
        form.focus = form.fields.len();
        let FormEvent::Submit(action) = form.handle(key(KeyCode::Enter), lang) else {
            panic!("explicit OK must submit");
        };
        assert_eq!(action.parts().1.values["data_transport"], "telegram");
        assert!(!action.parts().1.values.contains_key("tracker"));
    }
}

#[test]
fn torrent_switch_renders_mouse_segments_and_masks_tracker_in_both_languages() {
    for lang in [UiLang::En, UiLang::Ru] {
        let mut state = super::super::profile_nav_fixture(false);
        state.form = Some(Form::new(
            ActionKind::CreateSpot,
            ActionTarget::default(),
            lang,
        ));
        let transport = field(state.form.as_ref().unwrap(), "data_transport");
        let area = Rect::new(0, 0, 100, 40);
        let mut hits = HitMap::default();
        let mut buf = Buffer::empty(area);
        state.form.as_ref().unwrap().draw_with_hits(
            area,
            &mut buf,
            &Theme::default(),
            lang,
            &super::super::preview::View::Empty,
            false,
            &mut hits,
        );
        let mut segment = None;
        for y in 0..area.height {
            for x in 0..area.width {
                if let Some(HitTarget::RepoForm {
                    index,
                    option: Some(1),
                }) = hits.hit(x, y)
                    && index == transport
                {
                    segment = Some((index, Some(1)));
                }
            }
        }
        let (index, option) = segment.expect("BitTorrent segment hit");
        state.mouse_form(index, option, lang);
        let form = state.form.as_mut().unwrap();
        assert_eq!(form.fields[transport].value(), "torrent");
        fill(
            form,
            "tracker",
            "https://example.test/announce?token=private-value",
            lang,
        );
        form.focus = field(form, "tracker");
        let mut buf = Buffer::empty(area);
        form.draw(
            area,
            &mut buf,
            &Theme::default(),
            lang,
            &super::super::preview::View::Empty,
            false,
        );
        let text: String = buf.content.iter().map(|c| c.symbol()).collect();
        assert!(text.contains(lang.tr("BitTorrent", "Торрент")));
        assert!(text.contains(lang.tr("Tracker URL", "URL трекера")));
        assert!(!text.contains("private-value"));
        assert!(!text.contains("example.test"));
        form.focus = form.fields.len();
        assert!(matches!(
            form.handle(key(KeyCode::Enter), lang),
            FormEvent::Keep
        ));
        assert!(form.error.is_some());
    }
}
