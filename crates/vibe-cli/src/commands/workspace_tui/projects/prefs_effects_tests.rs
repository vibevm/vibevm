#![deny(unsafe_code)]
use super::*;
use crate::commands::{
    tree::tui::theme::{PaletteName, Tier},
    workspace_tui::prefs_effects_tests::World,
};
use ratatui_core::style::Color;

fn register(w: &World) {
    w.git(&["init", "-q"]);
    w.set(
        "repo.display_name_and_shortcode",
        "{name='SidebarProbe',shortcode='sp'}",
    );
    Catalog::update(&WtEnv::from_process(), |c| {
        assert!(c.insert(Project::new(&w.0, Kind::Git, "local")));
        Ok(())
    })
    .unwrap();
}
fn frame(projects: &mut Projects) -> Buffer {
    assert!(projects.handle(&Event::Key(KeyCode::F(5).into()), UiLang::En));
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let area = Rect::new(0, 0, 140, 20);
    let mut buffer = Buffer::empty(area);
    projects.draw(area, &mut buffer, &theme, UiLang::En, &[]);
    buffer
}
// witness: SET-REPO-HIDE-FROM-SIDEBAR
#[test]
fn hide_from_sidebar() {
    World::run(|w| {
        register(&w);
        let mut projects = Projects::default();
        for hidden in [false, true, false] {
            w.set("repo.hide_from_sidebar", hidden);
            let buf = frame(&mut projects);
            let text: String = buf.content.iter().map(|c| c.symbol()).collect();
            assert_eq!(text.contains("SidebarProbe"), !hidden, "{text}");
            assert_eq!(text.contains("No entries"), hidden);
        }
    });
}
// witness: SET-REPO-ICON-AND-COLOR
#[test]
fn icon_and_color() {
    World::run(|w| {
        register(&w);
        let mut projects = Projects::default();
        for (icon, hex, expected) in [
            ("QZ", "#11aa22", Color::Rgb(17, 170, 34)),
            ("XY", "#dd3344", Color::Rgb(221, 51, 68)),
        ] {
            w.set(
                "repo.icon_and_color",
                format!("{{icon='{icon}',color='{hex}'}}"),
            );
            let buf = frame(&mut projects);
            let row = buf
                .content
                .chunks(buf.area.width.into())
                .find(|row| {
                    row.iter()
                        .map(|c| c.symbol())
                        .collect::<String>()
                        .contains("SidebarProbe")
                })
                .unwrap();
            let pos = row
                .windows(2)
                .position(|pair| pair.iter().map(|c| c.symbol()).collect::<String>() == icon)
                .expect("missing monogram");
            assert_eq!(row[pos].fg, expected);
            assert_eq!(row[pos + 1].fg, expected);
        }
    });
}
