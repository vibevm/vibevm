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

#[test]
fn prompt_runs_commands_and_paints_on_enter() {
    let root = tempfile::tempdir().unwrap();
    let mut d = Display::start(root.path());
    d.set("status-left", "WEST");
    d.prefix(b":");
    d.type_text("set-option -g status-position top");
    d.tick(b"\r");
    assert!(d.row(0).contains("WEST"), "{}", d.text());
    assert_eq!(d.run("show-options -gv status-position").trim(), "top");
    d.prefix(b":");
    d.type_text("rename-window Orchard");
    d.tick(b"\r");
    assert!(d.run("list-windows").contains("Orchard"));
    d.prefix(b":");
    d.type_text("not-a-command");
    d.tick(b"\r");
    assert!(d.row(35).contains("Error:"), "{}", d.text());
    for cmd in ["settings", ":settings"] {
        d.prefix(b":");
        d.type_text(cmd);
        d.tick(b"\r");
        assert!(d.row(0).contains("Settings"), "{}", d.text());
        d.tick(b"\x1b");
    }
}

#[test]
fn view_only_cannot_open_prompt() {
    let root = tempfile::tempdir().unwrap();
    let mut d = Display::start(root.path());
    d.stream = std::os::unix::net::UnixStream::connect(root.path().join("run/live.sock")).unwrap();
    d.run("attach-session -r -t demo");
    let frame = d.ask(serde_json::json!({"Display":{"opening":"desktop","size":[120,36,0,0],"color":true,"russian":false,"fresh":false}}));
    d.term.feed(frame.as_bytes());
    d.prefix(b":");
    assert!(d.row(35).contains("View only"), "{}", d.text());
    assert!(!d.text().contains(":▏"));
}
