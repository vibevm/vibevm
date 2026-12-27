#![deny(unsafe_code)]
use super::{
    state::PrefsApp,
    vis1a_settings_frames::{ansi, fixture, frame, key},
};
use crate::commands::{
    tg_i18n::UiLang::{self, *},
    tree::tui::theme::Tier,
};
use ratatui_crossterm::crossterm::event::KeyCode as K;
fn sample(page: usize, l: UiLang, t: Tier) -> PrefsApp {
    let mut a = fixture(page, l, t);
    let mut live = a.agents.draft.clone();
    live.limit = 256;
    live.awake = 0;
    a.agents.sync(&live);
    a.agents.usage = Some([9, 4, 1]);
    if page == 6 {
        key(&mut a, K::Right);
        a.agents.awake_by = Some(
            l.tr("migrate-db and bench-x", "migrate-db и bench-x")
                .into(),
        );
    }
    a
}
#[test]
fn export_extended_frames() {
    let dir = std::env::var_os("VIS1_EXT_FRAMES_DIR").map(std::path::PathBuf::from);
    for (l, t, w, h) in [
        (Ru, Tier::T3, 120, 36),
        (En, Tier::T3, 120, 36),
        (Ru, Tier::T0, 120, 36),
        (Ru, Tier::T3, 64, 24),
    ] {
        for (name, page) in [("13-settings-limits", 5), ("14-settings-power", 6)] {
            let mut a = sample(page, l, t);
            let b = frame(&mut a, w, h);
            if page == 6 {
                assert_eq!(a.agents.dirty, 1);
                assert_eq!(a.agents.draft.awake, 1);
            }
            if let Some(dir) = &dir {
                std::fs::create_dir_all(dir).unwrap();
                std::fs::write(
                    dir.join(format!("{name}-{}-{t:?}-{w}x{h}.ansi", l.tr("en", "ru"))),
                    ansi(&b),
                )
                .unwrap();
            }
        }
    }
}
pub(super) const KEY: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIAABAgMEBQYHCAkKCwwNDg8QERITFBUWFxgZGhscHR4f";
