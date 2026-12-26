#![deny(unsafe_code)]
use super::super::agents_stage::Session;
use super::super::{Screen, WorkspaceApp};
use super::*;
use crate::commands::tree::tui::theme::{PaletteName, Theme, Tier};
use ratatui_core::{buffer::Buffer, layout::Rect};
use vibe_agents::{
    AttentionState, Tier1Agent,
    sets::{HostQualifiedId, SetMember},
    transfer::{KarmanEntry, KarmanStore, Provenance},
};

fn fixture(l: UiLang) -> Stage {
    let mut st = Stage::default();
    let id = SetMember::Agent(HostQualifiedId {
        host: "local".into(),
        id: "auth-retry".into(),
    });
    st.sessions.insert(
        id.clone(),
        Session {
            title: "auth-retry".into(),
            branch: "feat/auth-retry".into(),
            cwd: "/workspace/wt3".into(),
            root: "/workspace/wt3".into(),
            provider: Some(Tier1Agent::Claude),
            attention: Some(AttentionState::Asking),
            ..Default::default()
        },
    );
    st.order.push(id.clone());
    st.layout.place(1, id);
    st.ru = l == UiLang::Ru;
    let code = "pub fn backoff(attempt: u32) -> Duration {\n  Duration::from_millis(100 * 2u64.pow(attempt.min(6)))\n}";
    let mut entries = Vec::new();
    for (i, (text, kind, agent, path, lines, time)) in [
        (
            code,
            SourceKind::Code,
            "auth-retry",
            Some("src/auth/retry.rs"),
            Some((88, 90)),
            871,
        ),
        (
            "test db::retry ... FAILED",
            SourceKind::Output,
            "bench-x",
            None,
            None,
            869,
        ),
        (
            l.tr(
                "Consider counting attempts from 0…",
                "«Предлагаю считать попытки с 0…»",
            ),
            SourceKind::Reply,
            "auth-retry",
            None,
            None,
            867,
        ),
        (
            "9f3c2e1 fix: off-by-one in retry",
            SourceKind::Commit,
            "",
            None,
            None,
            860,
        ),
        (
            "https://docs.rs/backoff/0.4",
            SourceKind::Link,
            "ui-polish",
            None,
            None,
            838,
        ),
        (
            "cargo test -p auth",
            SourceKind::Output,
            "",
            None,
            None,
            820,
        ),
        (
            "crates/auth/src/lib.rs",
            SourceKind::Path,
            "",
            Some("crates/auth/src/lib.rs"),
            None,
            792,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        entries.push(KarmanEntry {
            id: format!("fragment-{i}"),
            fragment: Fragment {
                text: text.into(),
                provenance: Provenance {
                    source_kind: kind,
                    agent_id: (!agent.is_empty()).then(|| agent.into()),
                    host: Some("local".into()),
                    turn_id: (i == 0).then(|| "14".into()),
                    terminal_title: (i == 0).then(|| "Update src/auth/retry.rs".into()),
                    path: path.map(Into::into),
                    line_range: lines,
                    captured_at_ms: std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap()
                        .as_secs()
                        / 86400
                        * 86400000
                        + time * 60_000,
                    ..Default::default()
                },
                secret: false,
            },
        });
    }

    for (i, (label, text, shell)) in [
        ("retry.rs:88–90", code, false),
        (
            l.tr("CI #4121 failed", "«CI #4121 упал»"),
            "test db::retry ... FAILED",
            false,
        ),
        ("cargo test -p auth", "cargo test -p auth", true),
        (
            l.tr("migration plan", "план миграции"),
            l.tr(
                "Migration plan: update schema",
                "План миграции: обновить схему",
            ),
            false,
        ),
        ("PR #430", "https://example.test/pull/430", false),
        ("schema.rs:12–40", "pub struct Schema;", false),
    ]
    .into_iter()
    .enumerate()
    {
        let slot = "абвгде".chars().nth(i).unwrap();
        if i >= 3 {
            entries.push(KarmanEntry {
                id: format!("pin-{i}"),
                fragment: Fragment {
                    text: text.into(),
                    provenance: Provenance {
                        agent_id: Some(["migrate-db", "docs-fix", "migrate-db"][i - 3].into()),
                        source_kind: [SourceKind::Reply, SourceKind::Link, SourceKind::Code][i - 3],
                        ..Default::default()
                    },
                    secret: false,
                },
            });
        }
        st.slots.insert(
            slot,
            Preset {
                slot,
                id: format!("preset-{i}"),
                label: label.into(),
                text: text.into(),
                kind: if shell {
                    Kind::ShellCommand
                } else {
                    Kind::AgentPrompt
                },
                scope: PresetScope::Global,
                enter: Some(false),
                origin: Origin::User,
            },
        );
    }
    st.pocket = KarmanStore::projection(entries);
    st
}
fn key(v: &mut PocketView, st: &mut Stage, code: K) -> Action {
    v.key(KeyEvent::new(code, M::NONE), st, UiLang::Ru)
}
#[test]
fn navigation_and_filter_chips() {
    let mut st = fixture(UiLang::Ru);
    let mut v = PocketView::default();
    key(&mut v, &mut st, K::Right);
    assert_eq!(v.cursor, 1);
    key(&mut v, &mut st, K::Down);
    assert_eq!(v.cursor, 4);
    key(&mut v, &mut st, K::Down);
    assert_eq!(v.cursor, 7);
    key(&mut v, &mut st, K::Up);
    assert_eq!(v.cursor, 6);
    key(&mut v, &mut st, K::Tab);
    assert_eq!(v.kind(), Some(SourceKind::Code));
    assert!(
        v.entries(&st)
            .iter()
            .all(|e| e.fragment.provenance.source_kind == SourceKind::Code)
    );
    for _ in 0..6 {
        key(&mut v, &mut st, K::Tab);
    }
    assert_eq!(v.kind(), None);
}
#[test]
fn search_filters_without_triggering_actions() {
    let mut st = fixture(UiLang::Ru);
    let mut v = PocketView::default();
    key(&mut v, &mut st, K::Char('/'));
    for c in "FAILED".chars() {
        key(&mut v, &mut st, K::Char(c));
    }
    assert_eq!(v.entries(&st).len(), 2);
    assert!(st.message.is_none());
    key(&mut v, &mut st, K::Backspace);
    assert_eq!(v.query, "FAILE");
    key(&mut v, &mut st, K::Esc);
    assert!(!v.searching);
    assert_eq!(v.entries(&st).len(), 2);
    key(&mut v, &mut st, K::Esc);
    assert_eq!(v.entries(&st).len(), 16);
}
#[test]
fn filtered_delete_removes_exact_ring_entry() {
    let mut st = fixture(UiLang::Ru);
    let mut v = PocketView {
        query: "FAILED".into(),
        cursor: 1,
        ..Default::default()
    };
    key(&mut v, &mut st, K::Delete);
    assert_eq!(st.pocket.entries().len(), 9);
    assert!(st.pocket.entries().iter().all(|e| e.id != "fragment-1"));
    assert_eq!(st.slots.len(), 6);
    key(&mut v, &mut st, K::Delete);
    assert_eq!(st.pocket.entries().len(), 9);
    assert_eq!(st.slots.len(), 5);
}
#[test]
fn quote_copy_send_pin_and_source_use_existing_stage_operations() {
    let mut st = fixture(UiLang::Ru);
    let mut v = PocketView::default();
    assert!(key(&mut v, &mut st, K::Char('Ц')) == Action::Desk);
    let m = st.message.take().unwrap();
    assert!(m.quote.unwrap().1.contains("pub fn"));
    assert!(m.recipient.is_some());
    key(&mut v, &mut st, K::Char('С'));
    assert!(st.clipboard.take().unwrap().contains("backoff"));
    assert!(v.key(KeyEvent::new(K::Enter, M::CONTROL), &mut st, UiLang::Ru) == Action::Desk);
    st.modal(KeyEvent::new(K::Enter, M::NONE), false);
    assert_eq!(st.message.take().unwrap().mode, 1);
    assert!(key(&mut v, &mut st, K::Char('О')) == Action::Desk);
    assert!(matches!(
        st.requests.pop_back(),
        Some(super::super::agents_stage::Request::Navigate(_))
    ));
    v.cursor = 6;
    key(&mut v, &mut st, K::Char('П'));
    key(&mut v, &mut st, K::Char('ж'));
    assert!(
        matches!(st.requests.pop_back(),Some(super::super::agents_stage::Request::Pin(id,p)) if id=="fragment-0" && p.slot=='ж')
    );
    key(&mut v, &mut st, K::Char('\"'));
    assert!(v.key(KeyEvent::new(K::Char('a'), M::NONE), &mut st, UiLang::En) == Action::Desk);
    assert!(matches!(
        st.requests.pop_back(),
        Some(super::super::agents_stage::Request::Delivery(
            _,
            "delivery.send",
            _
        ))
    ));
}
#[test]
fn release_events_do_not_delete_or_quote() {
    let mut st = fixture(UiLang::Ru);
    let mut v = PocketView {
        cursor: 6,
        ..Default::default()
    };
    v.key(
        KeyEvent::new_with_kind(K::Delete, M::NONE, KeyEventKind::Release),
        &mut st,
        UiLang::Ru,
    );
    assert_eq!(st.pocket.entries().len(), 10);
}
#[test]
fn occupied_pin_is_preserved_and_empty_search_is_safe() {
    let mut st = fixture(UiLang::Ru);
    let original = st.slots[&'а'].text.clone();
    let mut v = PocketView {
        cursor: 7,
        ..Default::default()
    };
    key(&mut v, &mut st, K::Char('П'));
    key(&mut v, &mut st, K::Char('а'));
    assert_eq!(st.slots[&'а'].text, original);
    assert!(st.status.contains("занята"));
    v.query = "no matching fragment".into();
    for code in [K::Down, K::Up, K::Delete, K::Char('Ц')] {
        key(&mut v, &mut st, code);
    }
    assert_eq!(st.pocket.entries().len(), 10);
    assert!(st.message.is_none());
}
#[test]
fn shift_four_and_return_tabs() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = WorkspaceApp::new(Screen::Agents, None, tmp.path().into(), None, true);
    for (digit, pocket, inbox) in [
        ('4', true, false),
        ('2', false, true),
        ('4', true, false),
        ('1', false, false),
    ] {
        app.agent_input(KeyEvent::new(K::Char(digit), M::SHIFT), false);
        assert_eq!(
            (app.roster.pocket_active, app.roster.inbox_active),
            (pocket, inbox)
        );
    }
    app.agent_input(KeyEvent::new(K::Char('4'), M::SHIFT), false);
    app.agent_input(KeyEvent::new(K::Char('/'), M::NONE), false);
    app.agent_input(KeyEvent::new(K::Char('!'), M::NONE), false);
    assert!(app.roster.pocket_active);
    assert_eq!(app.roster.pocket_view.query, "!");
    app.agent_input(KeyEvent::new(K::Esc, M::NONE), false);
    app.agent_input(KeyEvent::new(K::Esc, M::NONE), false);
    app.roster.pult.stage = fixture(UiLang::En);
    app.agent_input(KeyEvent::new(K::Char('Q'), M::NONE), false);
    assert!(!app.roster.pocket_active);
    assert!(app.roster.pult.stage.message.is_some());
}
// Serialize existing buffer styles; this codec never chooses UI colors.
fn ansi(b: &Buffer) -> String {
    use ratatui_core::style::{Color as C, Modifier};
    fn color(prefix: u8, c: C) -> String {
        let n = match c {
            C::Reset => return String::new(),
            C::Rgb(r, g, b) => return format!("\x1b[{prefix};2;{r};{g};{b}m"),
            C::Indexed(n) => n,
            C::Black => 0,
            C::Red => 1,
            C::Green => 2,
            C::Yellow => 3,
            C::Blue => 4,
            C::Magenta => 5,
            C::Cyan => 6,
            C::Gray => 7,
            C::DarkGray => 8,
            C::LightRed => 9,
            C::LightGreen => 10,
            C::LightYellow => 11,
            C::LightBlue => 12,
            C::LightMagenta => 13,
            C::LightCyan => 14,
            C::White => 15,
        };
        format!("\x1b[{prefix};5;{n}m")
    }
    let mut out = String::new();
    for row in b.content.chunks_exact(b.area.width as usize) {
        for cell in row {
            out.push_str("\x1b[0m");
            out.push_str(&color(38, cell.fg));
            out.push_str(&color(48, cell.bg));
            for (m, a) in [
                (Modifier::BOLD, 1),
                (Modifier::REVERSED, 7),
                (Modifier::UNDERLINED, 4),
            ] {
                if cell.modifier.contains(m) {
                    out.push_str(&format!("\x1b[{a}m"));
                }
            }
            out.push_str(cell.symbol());
        }
        out.push_str("\x1b[0m\n");
    }
    out
}
#[test]
fn frames_and_export() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    for (w, h, l, tier) in [
        (120, 36, UiLang::Ru, Tier::T3),
        (120, 36, UiLang::En, Tier::T3),
        (120, 36, UiLang::Ru, Tier::T0),
        (64, 24, UiLang::Ru, Tier::T3),
    ] {
        let mut app = WorkspaceApp::new(Screen::Agents, None, tmp.path().into(), None, true);
        app.lang = l;
        app.offline = false;
        app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
        app.roster.fixture = true;
        app.roster.pocket_active = true;
        app.roster.pult.stage = fixture(l);
        let mut b = Buffer::empty(Rect::new(0, 0, w, h));
        let chrome = app.chrome_height_for(w);
        app.draw_chrome(Rect::new(0, 0, w, chrome), &mut b);
        app.roster
            .draw(Rect::new(0, chrome, w, h - chrome), &mut b, &app.theme, l);
        let plain: String = b.content.iter().map(|c| c.symbol()).collect();
        assert!(plain.contains(l.tr("PINNED", "ЗАКРЕПЛЁННЫЕ")));
        assert!(plain.contains(l.tr("Pocket", "Карман")));
        if w == 120 {
            assert!(plain.contains(l.tr("SOURCE", "ИСТОЧНИК")));
            assert!(plain.contains("backoff"));
        }
        let text = ansi(&b);
        if tier == Tier::T3 {
            assert!(text.contains("[38;2;") && text.contains("[48;2;"));
        }
        if tier == Tier::T0 {
            assert!(!text.contains("[38;") && !text.contains("[48;"));
            assert!(!plain.chars().any(|c| "╭╮╰╯│▌◆⇧".contains(c)));
        }
        if let Some(dir) = std::env::var_os("VIS1_FRAMES_DIR") {
            let dir = std::path::PathBuf::from(dir);
            std::fs::create_dir_all(&dir)?;
            std::fs::write(
                dir.join(format!(
                    "20-pocket-{}-{tier:?}-{w}x{h}.ansi",
                    l.tr("en", "ru")
                )),
                text,
            )?;
        }
        if w == 64 {
            app.roster.pocket_view.preview = true;
            app.roster
                .draw(Rect::new(0, chrome, w, h - chrome), &mut b, &app.theme, l);
            let text: String = b.content.iter().map(|c| c.symbol()).collect();
            assert!(text.contains("backoff"));
        }
    }
    Ok(())
}
