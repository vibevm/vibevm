#![deny(unsafe_code)]
use super::super::{Screen, WorkspaceApp};
use super::{vis1a_frames::ansi, *};
use crate::commands::tree::tui::{
    theme::PaletteName,
    ui::{
        DangerModalState,
        danger_modal_rich::{ConfirmTone, DangerRow},
    },
};
const PATH: &str = r"\\build-01\ci\4121\test.log";
fn affected(l: UiLang) -> Vec<DangerRow> {
    [
        ("◆", "auth-retry", "claude", "0:42"),
        ("◆", "ui-polish", "codex", "3:10"),
        ("⠹", "migrate-db", "opencode", "5:21"),
        ("⠼", "bench-x", "codex", "1:02"),
    ]
    .into_iter()
    .map(|(glyph, name, provider, time)| {
        let (role, label) = if glyph == "◆" {
            (Role::Danger, l.tr("waiting for you", "ждёт вас"))
        } else {
            (Role::Foam, l.tr("running", "работает"))
        };
        DangerRow {
            glyph: glyph.into(),
            name: name.into(),
            detail: provider.into(),
            status: format!("{label} {time}"),
            glyph_role: role,
            status_role: role,
        }
    })
    .collect()
}
fn log(b: &mut Buffer, t: &Theme) -> (u16, u16) {
    let wide = b.area.width >= 100;
    let x = if wide { 38 } else { 34 };
    let y = if wide { 11 } else { 3 };
    let body = Rect::new(33, y - 2, b.area.width - 34, b.area.height - y - 2);
    for pos in body.positions() {
        b[pos].reset();
        b[pos].set_style(t.base());
    }
    if wide {
        b.set_string(
            34,
            9,
            if t.tier() == Tier::T0 { "*" } else { "●" },
            t.role_fg(Role::Success),
        );
        b.set_string(
            36,
            9,
            "The CI log for the failing run is on the build share:",
            t.text(),
        );
        b.set_string(
            36,
            13,
            "Lines 880-940 show the retry loop giving up after 7 attempts.",
            t.key_desc(),
        );
    }
    b.set_string(x, y, PATH, t.text());
    (x, y)
}
#[test]
fn export_extended_confirmations() -> anyhow::Result<()> {
    let Some(dir) = std::env::var_os("VIS1_FRAMES_DIR").map(std::path::PathBuf::from) else {
        return Ok(());
    };
    std::fs::create_dir_all(&dir)?;
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("vibevm");
    std::fs::create_dir_all(&root)?;
    for (w, h, l, tier) in [
        (120, 36, UiLang::Ru, Tier::T3),
        (120, 36, UiLang::En, Tier::T3),
        (120, 36, UiLang::Ru, Tier::T0),
        (64, 24, UiLang::Ru, Tier::T3),
    ] {
        let mut app = WorkspaceApp::new(Screen::Agents, None, root.clone(), None, true);
        app.lang = l;
        app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
        vis1b_pult_frames::populate(&mut app, false, tier == Tier::T0);
        for (index, name) in [
            "15-confirm-stop-all",
            "16-confirm-daemon-restart",
            "17-confirm-network-path",
            "18-automation-paused-banner",
        ]
        .into_iter()
        .enumerate()
        {
            let mut b = Buffer::empty(Rect::new(0, 0, w, h));
            vis1b_pult_frames::backdrop(&mut app, &mut b, index == 3);
            let t = &app.theme;
            let top = if w < 72 { 2 } else { 0 };
            let area = Rect::new(0, top, w, h - 2 - top);
            if index < 2 {
                let m = panels::batch(
                    l,
                    index == 1,
                    affected(l),
                    2,
                    Some(l.tr(
                        "daemon 1.4.2 → 1.4.3 after vibe update",
                        "демон 1.4.2 → 1.4.3 после обновления vibe",
                    )),
                    tier,
                );
                overlays::show(
                    area,
                    &mut b,
                    t,
                    l,
                    m,
                    &DangerModalState::new(),
                    ConfirmTone::Danger,
                );
            } else if index == 2 {
                let anchor = log(&mut b, t);
                let m = panels::network(l, PATH, "auth-retry", Some("14:31"), anchor, true);
                overlays::show(
                    area,
                    &mut b,
                    t,
                    l,
                    m,
                    &DangerModalState::normal(),
                    ConfirmTone::Normal,
                );
            }
            app.draw_chrome(Rect::new(0, 0, w, app.chrome_height_for(w)), &mut b);
            let locale = l.tr("en", "ru");
            std::fs::write(
                dir.join(format!("{name}-{locale}-{tier:?}-{w}x{h}.ansi")),
                ansi(&b),
            )?;
        }
    }
    Ok(())
}
