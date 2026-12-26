#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::theme::{PaletteName, Tier};
pub(in super::super) fn fixture(l: UiLang) -> ViewState {
    let now = DateTime::parse_from_rfc3339("2026-12-25T13:12:00Z")
        .unwrap()
        .timestamp_millis();
    let mut rows = vec![];
    for (i, (title, provider, status, duration, cents, subtitle)) in [
        (
            "docs-fix",
            "claude",
            "success",
            38,
            41,
            l.tr("PR #430 · merged", "PR #430 · слит"),
        ),
        (
            "auth-retry#1",
            "claude",
            "interrupted",
            12,
            18,
            l.tr(
                "interrupted by you · branch kept",
                "прервано вами · ветка осталась",
            ),
        ),
        (
            "retry-design",
            "codex",
            "success",
            24,
            30,
            l.tr("plan in Pocket (g)", "план в Кармане (г)"),
        ),
        (
            "flaky-418",
            "opencode",
            "limit",
            62,
            92,
            l.tr(
                "stopped at context limit",
                "остановлен на пределе контекста",
            ),
        ),
        (
            "auth-client",
            "claude",
            "success",
            130,
            174,
            l.tr("PR #401 · merged", "PR #401 · слит"),
        ),
        (
            "bench-pool",
            "codex",
            "success",
            41,
            38,
            l.tr("report · 3 files", "отчёт · 3 файла"),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        rows.push(Entry {
            id: title.into(),
            title: title.into(),
            provider: provider.into(),
            status: status.into(),
            duration_minutes: duration,
            cents,
            subtitle: subtitle.into(),
            started_ms: now - (i / 2) as i64 * 86400000,
            ..Default::default()
        })
    }
    for i in 0..8 {
        rows.push(Entry {
            id: i.to_string(),
            title: format!("auth-test-{i}"),
            provider: "codex".into(),
            started_ms: now - 3 * 86400000,
            cents: if i == 0 { 30 } else { 27 },
            ..Default::default()
        })
    }
    let query = l.tr("retries auth", "ретраи auth");
    for e in &mut rows {
        e.text = query.into()
    }
    let e = &mut rows[0];
    e.path = "docs/retry".into();
    e.diff = l
        .tr("wt4 · 6 files +212 -18", "wt4 · 6 файлов +212 -18")
        .into();
    e.turns = 31;
    e.summary=l.tr("Documented the retry policy in docs/auth.md: delay 100 ms × 2ⁿ, capped at 6.4 s, 7 attempts. Added a configuration example and pool timeout section.","Описал политику повторов в docs/auth.md: задержка 100 мс × 2ⁿ, не больше 6,4 с, 7 попыток. Добавил пример настройки и раздел про таймаут пула.").into();
    e.prompt = l
        .tr("Check links and open a PR", "Проверь ссылки и открой PR")
        .into();
    e.text=format!("{}\n{query}",l.tr("Opened PR #430: «docs: retry policy»\nLinks checked, 0 broken\n…policy for retries in auth…","Открыл PR #430: «docs: retry policy»\nСсылки проверены, 0 битых\n…политику ретраев клиента auth…"));
    let weekly = rows.iter().map(|e| e.cents).sum();
    ViewState {
        rows,
        now,
        query: query.into(),
        enabled: true,
        weekly,
        ..Default::default()
    }
}
#[test]
fn frames_and_navigation() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    for l in [UiLang::Ru, UiLang::En] {
        for tier in [Tier::T3, Tier::T0] {
            let mut app = WorkspaceApp::new(Screen::Agents, None, dir.path().into(), None, true);
            app.lang = l;
            app.offline = false;
            app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
            app.roster.fixture = true;
            app.roster.history = fixture(l);
            app.agent_input(KeyEvent::new(K::Char('5'), M::SHIFT), false);
            assert!(app.roster.tab == Tab::History);
            let b = frame(&mut app);
            let text: String = b.content.iter().map(|c| c.symbol()).collect();
            for word in [
                "docs-fix",
                "auth-client",
                "$6.12",
                l.tr("SUMMARY", "ИТОГ"),
                l.tr("Open full journal", "Открыть журнал целиком"),
            ] {
                assert!(text.contains(word), "{word}: {text}")
            }
            if let Some(root) = std::env::var_os("W5_VIS_DIR") {
                let name = format!("21-history-{}-{tier:?}-120x36", l.tr("en", "ru"));
                let root = PathBuf::from(root);
                std::fs::create_dir_all(root.join("live"))?;
                std::fs::create_dir_all(root.join("side-by-side"))?;
                std::fs::write(root.join(format!("live/{name}.ansi")), ansi(&b))?;
                anyhow::ensure!(
                    std::process::Command::new("python3")
                        .args(["-I", "-c", include_str!("capture.py")])
                        .arg(root)
                        .arg(name)
                        .status()?
                        .success()
                )
            }
            for code in [K::Down, K::Char('Ж'), K::Down] {
                app.agent_input(KeyEvent::new(code, M::NONE), false);
            }
            assert_eq!(app.roster.history.cursor, 1);
            assert_eq!(app.roster.history.journal, Some(1));
            for code in [
                K::Esc,
                K::Char('/'),
                K::Esc,
                K::Char('/'),
                K::Char('4'),
                K::Char('1'),
                K::Char('8'),
                K::Enter,
            ] {
                app.agent_input(KeyEvent::new(code, M::NONE), false);
            }
            assert_eq!(app.roster.history.hits()[0].title, "flaky-418");
        }
    }
    Ok(())
}
fn frame(app: &mut WorkspaceApp) -> Buffer {
    let mut b = Buffer::empty(Rect::new(0, 0, 120, 36));
    let h = app.chrome_height_for(120);
    app.draw_chrome(Rect::new(0, 0, 120, h), &mut b);
    app.roster
        .draw(Rect::new(0, h, 120, 36 - h), &mut b, &app.theme, app.lang);
    b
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
