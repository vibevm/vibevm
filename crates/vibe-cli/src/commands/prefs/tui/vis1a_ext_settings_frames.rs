#![deny(unsafe_code)]
use super::{
    agents_pages_state::Host,
    state::PrefsApp,
    vis1a_settings_frames::{ansi, fixture, frame, key, text},
};
use crate::commands::{
    tg_i18n::UiLang::{self, *},
    tree::tui::theme::Tier,
};
use ratatui_crossterm::crossterm::event::KeyCode as K;
fn sample(page: usize, l: UiLang, t: Tier) -> PrefsApp {
    let mut a = fixture(page, l, t);
    let online = l.tr("● available", "● доступен");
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
    a.agents.hosts = [
        (
            "◉",
            l.tr("here", "здесь"),
            l.tr("this PC", "этот ПК"),
            online,
            "6",
            "~/src/vibevm",
            "localhost",
            "—",
        ),
        (
            "⇄",
            "build-01",
            "SSH",
            l.tr("● online · 18 ms", "● доступен · 18 мс"),
            "2",
            "/srv/vibevm",
            l.tr(
                "dev@build-01.lan:22 · via ~/.ssh/config",
                "dev@build-01.lan:22 · через ~/.ssh/config",
            ),
            l.tr(
                "ED25519 SHA256:q3J…tW8 · trusted Dec 12",
                "ED25519 SHA256:q3J…tW8 · доверен 12 дек",
            ),
        ),
        (
            "▣",
            "Ubuntu-24.04",
            "WSL",
            online,
            "0",
            "/home/dev/vibevm",
            "Ubuntu-24.04",
            "—",
        ),
        (
            "▢",
            "dev-vm",
            l.tr("VM", "ВМ"),
            l.tr("○ stopped", "○ отключён"),
            "—",
            "/work/vibevm",
            "dev-vm",
            "—",
        ),
        (
            "⇄",
            "gpu-box",
            "SSH",
            l.tr("× offline 2 h", "× отключён 2 ч"),
            "1*",
            "/data/vibevm",
            "ml@gpu-box.example.org:2222",
            "ED25519",
        ),
    ]
    .into_iter()
    .map(
        |(icon, name, kind, status, count, path, address, key)| Host {
            icon,
            name,
            kind,
            status,
            count,
            path,
            address,
            key,
            trusted: name != "gpu-box",
            public_key: (name == "gpu-box").then_some(KEY),
        },
    )
    .collect();
    a.agents.host_index = 1;
    a
}
pub(super) const KEY: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIAABAgMEBQYHCAkKCwwNDg8QERITFBUWFxgZGhscHR4f";
const FP: &str = "SHA256:ZkAslGjFiUHdGf/WUL8rQvkib4PTvQatUV0OUQSncCA";
#[test]
fn host_confirmation_is_docked() {
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join("state");
    let canary = tmp.path().join(".ssh/known_hosts");
    std::fs::create_dir(canary.parent().unwrap()).unwrap();
    std::fs::write(&canary, "unchanged").unwrap();
    let mut a = sample(8, Ru, Tier::T3);
    a.agents.test_state = Some(state.clone());
    key(&mut a, K::End);
    for cancel in [K::Enter, K::Esc, K::Char('3')] {
        key(&mut a, K::Char('П'));
        assert!(a.agent_captures());
        key(&mut a, K::Home);
        key(&mut a, cancel);
        assert!(!a.agent_captures());
        assert!(!a.agents.hosts[4].trusted);
    }
    assert!(!state.exists());
    key(&mut a, K::Enter);
    for c in ['c', 'C', 'с', 'С'] {
        super::agents_host_key::handle(&mut a, K::Char(c), |s| s == FP);
        assert_eq!(a.flash.as_deref(), Some("Отпечаток скопирован"));
    }
    let strip = text(&mut a, 120, 36);
    for label in [
        "Новый хост gpu-box",
        "ключ ED25519",
        "1 Доверять · 3 Отмена · С Копировать",
        "Ввод — отмена",
        "Отпечаток скопирован",
    ] {
        assert!(strip.contains(label), "{strip}");
    }
    assert!(!strip.contains("known_hosts") && !strip.contains("Trust"));
    a.agents.test_state = Some(canary.parent().unwrap().into());
    key(&mut a, K::Char('1'));
    assert!(!a.agents.hosts[4].trusted && a.agent_captures());
    a.agents.test_state = Some(state.clone());
    key(&mut a, K::Char('1'));
    assert_eq!(
        std::fs::read_to_string(state.join("known_hosts")).unwrap(),
        format!("gpu-box ssh-ed25519 {KEY}\n")
    );
    assert_eq!(std::fs::read_to_string(canary).unwrap(), "unchanged");
    assert!(a.agents.hosts[4].trusted);
    assert!(!a.agent_captures());
    key(&mut a, K::Home);
    key(&mut a, K::Enter);
    assert_eq!(text(&mut a, 120, 36).contains("PowerShell"), cfg!(windows));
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
        for (name, page) in [
            ("13-settings-limits", 5),
            ("14-settings-power", 6),
            ("23-settings-hosts", 8),
            ("24-confirm-host-key", 8),
        ] {
            let mut a = sample(page, l, t);
            if name.starts_with("24") {
                key(&mut a, K::End);
                key(&mut a, K::Enter);
                assert!(a.agent_captures());
            }
            let b = frame(&mut a, w, h);
            let contents = b.content().iter().map(|c| c.symbol()).collect::<String>();
            if name.starts_with("24") {
                for part in ["ml@gpu-box.example.org:2222", "SHA256:"] {
                    assert!(contents.contains(part), "{contents}")
                }
            } else if page == 6 {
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
