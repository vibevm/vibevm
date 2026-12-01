//! Drive real key handling and the async result queue, not the decoder in the renderer.
use super::*;
use base64::Engine as _;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers};
fn key(s: &mut ReposState, c: KeyCode, l: UiLang) {
    s.handle(KeyEvent::new(c, KeyModifiers::NONE), l);
}
fn settled(s: &mut ReposState) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        s.poll();
        if matches!(s.preview.view, preview::View::Image(_)) {
            return;
        }
        assert!(
            std::time::Instant::now() < end,
            "preview worker did not deliver an image"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
fn frame(s: &mut ReposState, l: UiLang) -> String {
    let area = Rect::new(0, 0, 110, 34);
    let mut b = Buffer::empty(area);
    s.draw(area, &mut b, &Theme::default(), l);
    b.content.iter().map(|c| c.symbol()).collect()
}
#[test]
fn publish_and_local_detail_render_actual_png_in_both_languages() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("org.demo/demo/v1.0.0");
    std::fs::create_dir_all(&dir).unwrap();
    let png=base64::engine::general_purpose::STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC").unwrap();
    std::fs::write(dir.join("cover.png"), &png).unwrap();
    std::fs::write(root.path().join("test.png"), png).unwrap();
    for lang in [UiLang::En, UiLang::Ru] {
        let entry = RepoEntry {
            name: "demo".into(),
            kind: data::RepoKind::SpotRaw,
            enabled: true,
            channel_or_source: String::new(),
            account: None,
            account_id: None,
            depth: None,
            repo_id: None,
            peer_id: None,
            source_scope: "global".into(),
            registry: Some(vibe_core::manifest::RegistrySection::new(
                "demo",
                "file:///demo",
            )),
            root: root.path().into(),
        };
        let row = PackageRow {
            repo: "demo".into(),
            name: "demo".into(),
            group: "org.demo".into(),
            version: "1.0.0".into(),
            kind: "flow".into(),
            description: String::new(),
            post_msg_id: None,
            content_sha256: None,
        };
        let mut s = ReposState::synthetic(vec![entry], vec![("demo".into(), vec![row])]);
        s.root = root.path().into();
        key(&mut s, KeyCode::Char('p'), lang);
        let idx = s
            .form
            .as_ref()
            .unwrap()
            .fields
            .iter()
            .position(|f| f.id == "image")
            .unwrap();
        for _ in 0..idx {
            key(&mut s, KeyCode::Tab, lang);
        }
        for c in "test.png".chars() {
            key(&mut s, KeyCode::Char(c), lang);
        }
        settled(&mut s);
        let rendered = frame(&mut s, lang);
        assert!(
            rendered.contains('▀')
                && rendered.contains("PNG · 1×1")
                && rendered.contains(lang.tr("Preview", "Превью")),
            "{rendered}"
        );
        key(&mut s, KeyCode::Enter, lang); // Finish the cover path edit.
        key(&mut s, KeyCode::Esc, lang);
        s.repos[0].kind = data::RepoKind::Embedded;
        s.repos[0].registry = None;
        key(&mut s, KeyCode::Tab, lang);
        key(&mut s, KeyCode::Enter, lang);
        settled(&mut s);
        assert!(frame(&mut s, lang).contains("PNG · 1×1"));
        key(&mut s, KeyCode::Char('V'), lang);
        assert!(s.preview.full);
        key(&mut s, KeyCode::Esc, lang);
        assert!(s.profile.card.is_some() && !s.preview.full);
    }
}
