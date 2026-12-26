#![deny(unsafe_code)]
use super::{
    input, render,
    settings_agents_pages::PAGES,
    state::{PrefsApp, PrefsCtx},
};
use crate::commands::{
    tg_i18n::UiLang::{self, *},
    tree::tui::{
        theme::{PaletteName, Role, Theme, Tier},
        ui::hit_map::HitMap,
    },
};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier},
    text::{Line, Span},
};
use ratatui_crossterm::crossterm::event::{Event, KeyCode as K, KeyEvent, KeyModifiers};
use vibe_settings::{loader::LayeredRaw, resolver::resolve, schema::Schema};
pub(super) fn fixture(page: usize, l: UiLang, tier: Tier) -> PrefsApp {
    let schema = Schema::new();
    let prefs = resolve(
        LayeredRaw::default(),
        &schema,
        Default::default(),
        Default::default(),
    );
    let mut app = PrefsApp::new(prefs, schema, PrefsCtx::new(true));
    app.lang = l;
    app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
    app.folded = app
        .rows
        .iter()
        .filter(|r| r.is_group && r.id != super::settings::GROUP_AGENTS)
        .map(|r| r.id.clone())
        .collect();
    app.rebuild();
    let index = (0..PAGES.len())
        .find(|&i| super::settings_agents_pages::slot(i) == page)
        .unwrap();
    assert!(app.select_search_target(&format!("vibe.prefs.agents.{}", PAGES[index].0), None));
    let mut live = crate::commands::workspace_tui::agents_stage::settings::Settings::default();
    live.shell.clear();
    live.args = "-l".into();
    live.separators = l.tr("space ()[]{}'\",;:", "пробел ()[]{}'\",;:").into();
    live.appearance.blink = true;
    for (id, names, date) in [
        (
            "claude",
            "auth-retry, docs-fix",
            l.tr("Dec 24 14:02", "24 дек 14:02"),
        ),
        ("codex", "ui-polish", l.tr("Dec 25 09:40", "25 дек 09:40")),
    ] {
        live.grants.insert(id.into());
        app.agents
            .details
            .insert(id.into(), (names.into(), date.into()));
    }
    app.agents.sync(&live);
    app.agents.default_shell = "/bin/zsh".into();
    app.agents.selected[2] = 2;
    app
}
pub(super) fn key(app: &mut PrefsApp, k: K) {
    let _ = input::handle(&Event::Key(KeyEvent::new(k, KeyModifiers::NONE)), app).unwrap();
}
pub(super) fn frame(app: &mut PrefsApp, w: u16, h: u16) -> Buffer {
    let (t, l) = (&app.theme, app.lang);
    let mut b = Buffer::empty(Rect::new(0, 0, w, h));
    b.set_style(b.area, t.base());
    let title = super::settings_agents_pages::title(app.open_page.as_deref().unwrap(), l).unwrap();
    let sep = if t.tier() == Tier::T0 { " > " } else { " ▸ " };
    let title = [
        " vibevm",
        l.tr("Settings", "Настройки"),
        l.tr("Agents", "Агенты"),
        title,
    ]
    .join(sep);
    b.set_stringn(0, 0, title, w as usize, t.text());
    if w >= 100 {
        let right = l.tr(
            "F1 Search  ? Help  F11 Full screen",
            "F1 Поиск  ? Справка  F11 Весь экран",
        );
        b.set_string(w - right.chars().count() as u16 - 1, 0, right, t.dim());
    }
    b.set_style(Rect::new(0, 1, w, 1), t.surface_band());
    let mut line = Line::default();
    for (i, label) in l
        .tr(
            "Agents|Files|Commit|Log|Worktrees|Tree|Repo|Network|Projects|Settings",
            "Агенты|Файлы|Коммит|Журнал|Рабочие деревья|Дерево|Репо|Сеть|Проекты|Настройки",
        )
        .split('|')
        .enumerate()
    {
        if w < 100 && (2..9).contains(&i) {
            continue;
        }
        let style = match i {
            0 => t.role_fg(Role::Iris),
            1..=4 => t.role_fg(Role::Foam),
            9 => t.settings_pill(),
            _ => t.role_fg(Role::Gold),
        };
        line.push_span(Span::styled(format!("{} {label}", (i + 1) % 10), style));
        line.push_span(Span::raw(if [0, 4, 7, 8].contains(&i) {
            if tier_ascii(t) { " | " } else { " │ " }
        } else {
            "  "
        }));
    }
    b.set_line(0, 1, &line, w);
    render::draw_live(
        Rect::new(0, 2, w, h - 2),
        &mut b,
        app,
        &mut HitMap::default(),
        &|_, k| k.into(),
    );
    b
}
fn tier_ascii(t: &Theme) -> bool {
    t.tier() == Tier::T0
}
pub(super) fn text(app: &mut PrefsApp, w: u16, h: u16) -> String {
    frame(app, w, h)
        .content()
        .chunks(w as usize)
        .map(|r| r.iter().map(|c| c.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}
#[test]
fn all_pages_in_both_languages() {
    for (i, (_, en, ru)) in PAGES.iter().enumerate() {
        for l in [En, Ru] {
            let mut app = fixture(super::settings_agents_pages::slot(i), l, Tier::T3);
            assert_eq!(
                app.rows
                    .iter()
                    .filter(|r| r.id.starts_with("vibe.prefs.agents."))
                    .count(),
                PAGES.len()
            );
            for (w, h) in [(120, 36), (64, 24)] {
                let s = text(&mut app, w, h);
                assert!(s.contains(l.tr(en, ru)) && s.contains("L1"), "{s}");
            }
        }
    }
}
#[test]
fn reset_is_default_cancel_and_disabled_after_revocation() {
    let mut a = fixture(3, Ru, Tier::T3);
    key(&mut a, K::End);
    for cancel in [K::Enter, K::Esc] {
        key(&mut a, K::Enter);
        assert!(a.captures_keys());
        assert!(text(&mut a, 120, 36).contains("Сбросить разрешения буфера"));
        key(&mut a, cancel);
        assert_eq!(a.agents.draft.grants.len(), 2);
        assert!(!a.captures_keys())
    }
    for k in [K::Enter, K::Tab, K::Enter] {
        key(&mut a, k)
    }
    assert!(a.agents.draft.grants.is_empty());
    assert!(a.has_unsaved_changes());
    key(&mut a, K::Enter);
    assert!(!a.captures_keys());
    assert!(text(&mut a, 120, 36).contains("разрешений нет"));
}
#[test]
fn terminal_scroll_and_edit() {
    let mut a = fixture(2, Ru, Tier::T3);
    let s = text(&mut a, 120, 36);
    assert!(s.contains("▼ ниже ещё 7: история команд, звонок"), "{s}");
    key(&mut a, K::PageDown);
    let s = text(&mut a, 120, 36);
    assert!(
        s.lines()
            .any(|r| r.contains("История команд") && r.contains("да")),
        "{s}"
    );
    key(&mut a, K::End);
    assert!(text(&mut a, 64, 24).contains("Переносы строк"));
}
#[test]
fn limits_and_power() {
    let mut a = fixture(5, Ru, Tier::T3);
    let s = text(&mut a, 120, 36);
    assert!(s.contains("от 16 до 1024"));
    for k in [K::Enter, K::Char('4'), K::Char('0'), K::Enter] {
        key(&mut a, k)
    }
    assert_eq!(a.agents.draft.limit, 40);
    let mut a = fixture(6, Ru, Tier::T3);
    for (w, h) in [(120, 36), (64, 24)] {
        let s = text(&mut a, w, h);
        for label in [
            "Не давать уснуть",
            "пока агенты работают",
            "всегда",
            "Не гасить экран",
        ] {
            assert!(s.contains(label), "{s}");
        }
    }
    for i in [1, 2, 0] {
        key(&mut a, K::Right);
        assert_eq!(a.agents.draft.awake, i)
    }
    key(&mut a, K::Down);
    key(&mut a, K::Enter);
    assert!(a.agents.draft.screen);
}
pub(super) fn ansi(b: &Buffer) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for row in b.content().chunks(b.area.width as usize) {
        let mut prev = None;
        // Ratatui reserves continuation cells for wide symbols; the terminal
        // advances across those columns when it writes the leading cell.
        let mut continuation = 0;
        for cell in row {
            if continuation > 0 {
                continuation -= 1;
                continue;
            }
            continuation = Span::raw(cell.symbol()).width().saturating_sub(1);
            let style = cell.style();
            if prev != Some(style) {
                out.push_str("\x1b[0");
                for (code, color) in [(38, cell.fg), (48, cell.bg)] {
                    match color {
                        Color::Indexed(i) => write!(out, ";{code};5;{i}").unwrap(),
                        c if c.to_string().starts_with('#') => {
                            let s = c.to_string();
                            let rgb = u32::from_str_radix(&s[1..], 16).unwrap();
                            write!(
                                out,
                                ";{code};2;{};{};{}",
                                rgb / 65536,
                                rgb / 256 % 256,
                                rgb % 256
                            )
                            .unwrap()
                        }
                        _ => {}
                    }
                }
                if cell.modifier.contains(Modifier::BOLD) {
                    out.push_str(";1")
                }
                out.push('m');
                prev = Some(style)
            }
            out.push_str(cell.symbol())
        }
        out.push_str("\x1b[0m\n")
    }
    out
}
#[test]
fn export_frames() {
    let Some(dir) = std::env::var_os("VIS1_FRAMES_DIR") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (l, t, w, h) in [
        (Ru, Tier::T3, 120, 36),
        (En, Tier::T3, 120, 36),
        (Ru, Tier::T0, 120, 36),
        (Ru, Tier::T3, 64, 24),
    ] {
        for (name, page) in [
            ("06-settings-delivery", 3),
            ("07-settings-reset-confirm", 3),
            ("12-settings-terminal", 2),
        ] {
            let mut a = fixture(page, l, t);
            if name.starts_with("07") {
                key(&mut a, K::End);
                key(&mut a, K::Enter)
            }
            let b = frame(&mut a, w, h);
            std::fs::write(
                dir.join(format!("{name}-{}-{t:?}-{w}x{h}.ansi", l.tr("en", "ru"))),
                ansi(&b),
            )
            .unwrap();
        }
    }
}

#[test]
fn links_and_terminal_controls_are_distinct() {
    let mut a = fixture(11, En, Tier::T3);
    let frame = text(&mut a, 120, 36);
    for label in ["Link clicks in Desk", "Load link preview", "UNC hosts"] {
        assert!(frame.contains(label), "{frame}");
    }
    let before = a.agents.draft.load_link_preview;
    key(&mut a, K::Down);
    key(&mut a, K::Char(' '));
    assert_ne!(before, a.agents.draft.load_link_preview);
    assert_eq!(a.agents.dirty, 1);
    let mut a = fixture(0, En, Tier::T3);
    let first = a.agents.draft.launch[0].clone();
    key(&mut a, K::Right);
    assert_eq!(a.agents.draft.launch[1], first);
    assert!(a.has_unsaved_changes());
    key(&mut a, K::Left);
    assert_eq!(a.agents.draft.launch[0], first);
    let mut a = fixture(2, En, Tier::T3);
    key(&mut a, K::End);
    for _ in 0..4 {
        key(&mut a, K::Up);
    }
    key(&mut a, K::Char(' '));
    assert_eq!(a.agents.draft.appearance.bright, Some(false));
    key(&mut a, K::Down);
    key(&mut a, K::Char(' '));
    assert!(!a.agents.draft.appearance.inactive_dim);
}
#[test]
fn hosts_are_only_in_network() {
    let app = fixture(0, En, Tier::T3);
    assert!(super::settings_agents_pages::index("vibe.prefs.agents.hosts").is_none());
    assert!(!app.rows.iter().any(|r| r.id == "vibe.prefs.agents.hosts"));
}

#[test]
fn link_click_choices_are_localized() {
    for (lang, label, values) in [
        (En, "Link clicks in Desk", ["menu", "open", "none"]),
        (
            Ru,
            "Щелчок по ссылке в Пульте",
            ["меню действий", "открыть", "ничего"],
        ),
    ] {
        let mut a = fixture(11, lang, Tier::T3);
        for (i, value) in values.iter().enumerate() {
            a.agents.draft.click = i;
            let s = text(&mut a, 120, 36);
            assert!(s.contains(label) && s.contains(value), "{s}");
        }
    }
}

#[test]
fn windows_target_constrains_shell_and_teams() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("settings.toml");
    let mut a = fixture(2, En, Tier::T3);
    a.bind_paths(
        path.clone(),
        tmp.path().join("repo"),
        tmp.path().join("local"),
    );
    a.agents.draft.launch_host = "ssh:build".into();
    if !cfg!(windows) {
        key(&mut a, K::Right);
        key(&mut a, K::Down);
    } else {
        key(&mut a, K::Home);
    }
    assert!(text(&mut a, 150, 46).contains("PowerShell version"));
    key(&mut a, K::Enter);
    assert!(a.agents.edit.is_none());
    key(&mut a, K::Down);
    key(&mut a, K::Right);
    key(&mut a, K::F(2));
    let raw = vibe_settings::loader::load_layer(&path)?;
    let t = &raw["agents"]["terminal"];
    assert_eq!(t["windows_shell"].as_str(), Some("cmd.exe"));
    assert_eq!(
        t["windows_powershell_version"].as_str(),
        Some("powershell.exe")
    );
    let mut a = fixture(0, Ru, Tier::T3);
    a.agents.target_windows = true;
    key(&mut a, K::End);
    let frame = text(&mut a, 160, 50);
    assert!(
        frame.contains("на Windows — в одном процессе") && !frame.contains("Отдельными агентами"),
        "{frame}"
    );
    for expect in [1, 0] {
        key(&mut a, K::Right);
        assert_eq!(a.agents.draft.teams_mode, expect);
    }
    Ok(())
}
#[test]
#[cfg(not(windows))]
fn native_teams_round_trip() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("settings.toml");
    for saved in [false, true] {
        let mut a = fixture(0, En, Tier::T3);
        a.bind_paths(
            path.clone(),
            tmp.path().join("repo"),
            tmp.path().join("local"),
        );
        key(&mut a, K::End);
        if !saved {
            key(&mut a, K::Left);
            key(&mut a, K::F(2));
        }
        assert_eq!(a.agents.draft.teams_mode, 2);
        assert!(text(&mut a, 160, 50).contains("Separate agents in Roster"));
    }
    let raw = vibe_settings::loader::load_layer(&path)?;
    assert_eq!(
        raw["agents"]["agent_teams_mode"].as_str(),
        Some("native-panes-shim")
    );
    Ok(())
}

#[test]
fn attention_keeps_unrelated_events_and_collapses_dependents() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("settings.toml");
    std::fs::write(
        &path,
        r#"[agents.attention]
notify=["asking","failed","review","automation"]"#,
    )?;
    let mut a = fixture(1, Ru, Tier::T3);
    a.bind_paths(
        path.clone(),
        tmp.path().join("repo"),
        tmp.path().join("local"),
    );
    a.agents.draft.launch_host = "ssh:build".into();
    assert_eq!(a.agents.page_rows(1, Ru).len(), 6);
    assert!(text(&mut a, 150, 46).contains("только сбои"));
    key(&mut a, K::End);
    key(&mut a, K::Enter);
    for c in "ssh:build".chars() {
        key(&mut a, K::Char(c));
    }
    for k in [
        K::Enter,
        K::Up,
        K::Right,
        K::Up,
        K::Right,
        K::Home,
        K::Right,
        K::F(2),
    ] {
        key(&mut a, k);
    }
    assert_eq!(a.agents.page_rows(1, Ru).len(), 1);
    let raw = vibe_settings::loader::load_layer(&path)?;
    let t = &raw["agents"]["attention"];
    assert_eq!(t["muted_hosts"][0].as_str(), Some("ssh:build"));
    let flags = t["notify"].as_table().unwrap();
    for name in ["asking", "failed", "automation", "shell-bell"] {
        assert_eq!(flags[name].as_bool(), Some(true), "{name}");
    }
    assert_eq!(flags["review"].as_bool(), Some(false));
    Ok(())
}

#[test]
fn attention_switches_drive_delivery_after_reload() -> anyhow::Result<()> {
    use vibe_agents::{
        AttentionState, PaneOwner, StatusEngine, Tier1Agent, WorkspaceRef,
        attention::{Context, Router},
    };
    let mut engine = StatusEngine::default();
    assert!(engine.register(
        PaneOwner {
            id: "a".into(),
            workspace: WorkspaceRef {
                host: "h".into(),
                worktree_id: "w".into()
            },
            provider: Some(Tier1Agent::Pi),
            pid: None,
            session_id: Some("session".into()),
            launch_token: "private".into(),
            structured: true,
            local: true,
        },
        0
    ));
    let mut row = engine.snapshot().rows.remove(0);
    row.turn_id = Some("turn".into());
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("settings.toml");
    std::fs::write(&path, "agents.attention.notify=['review','failed']")?;
    for (offset, (name, initial)) in [("asking", false), ("review", true), ("shell-bell", false)]
        .into_iter()
        .enumerate()
    {
        for expected in [!initial, initial] {
            let mut app = fixture(1, En, Tier::T3);
            app.bind_paths(
                path.clone(),
                tmp.path().join("repo"),
                tmp.path().join("local"),
            );
            key(&mut app, K::Home);
            for _ in 0..offset + 2 {
                key(&mut app, K::Down);
            }
            assert_eq!(app.agents.notices.flags[name], !expected);
            key(&mut app, K::Right);
            key(&mut app, K::F(2));
            assert_eq!(app.agents.dirty, 0, "{:?}", app.flash);
            let raw = vibe_settings::loader::load_layer(&path)?;
            let agents = raw["agents"].as_table().unwrap();
            assert_eq!(
                agents["attention"]["notify"][name].as_bool(),
                Some(expected)
            );
            let mut router = Router::default();
            router.apply_preferences(agents);
            let ctx = Context::default();
            let delivered = if name == "shell-bell" {
                router.terminal_bell(&row.owner.id, ctx, 1);
                router
                    .poll_bell(&row.owner.id, "shell", ctx, false, false, 300)
                    .is_some()
            } else {
                row.attention_state = if name == "asking" {
                    AttentionState::Asking
                } else {
                    AttentionState::Review
                };
                router.route(&row, ctx, false, 1).phone.is_some()
            };
            assert_eq!(delivered, expected, "{name}");
        }
    }
    Ok(())
}
