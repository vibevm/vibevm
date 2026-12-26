#![deny(unsafe_code)]
use super::Display;

impl Display {
    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.tick(c.encode_utf8(&mut [0; 4]).as_bytes());
        }
    }
}

#[test]
fn inline_motion_and_leader_jump() {
    for (ru, query, label, off, on, leader, row) in [
        (
            false,
            "motion",
            "Reduce motion",
            "Off",
            "On",
            "leader",
            "> Leader key",
        ),
        (
            true,
            "движения",
            "Меньше движения",
            "Выкл.",
            "Вкл.",
            "клавиша",
            "> Клавиша входа",
        ),
    ] {
        let root = tempfile::tempdir().unwrap();
        let mut d = Display::localized(root.path(), ru);
        let check = |d: &Display, state: &str| {
            let text = d.text();
            assert!(
                text.lines()
                    .any(|line| line.contains(label) && line.contains(state)),
                "{text}"
            );
        };
        d.prefix(b" ");
        d.type_text(query);
        check(&d, off);
        d.tick(b" ");
        check(&d, on);
        let source = std::fs::read_to_string(root.path().join("user/settings.toml")).unwrap();
        assert!(
            super::VibemuxSettings::load_user(&source)
                .unwrap()
                .effective()
                .reduced_motion
        );
        d.type_text(leader);
        d.tick(b"\r");
        assert!(d.text().contains(row), "{}", d.text());
        d.tick(b"\x1b");
        d.prefix(b" ");
        d.type_text(&label.to_lowercase());
        check(&d, on);
        d.tick(b" ");
        check(&d, off);
    }
}
