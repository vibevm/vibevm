#![deny(unsafe_code)]
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    widgets::Widget,
};
use vibe_mux::protocol::{PaneId, SessionId, Size};
use vibe_tui_kit::{
    UiLang, UiTier,
    collision::Terminal,
    theme::{mix_color, palette::*},
    widgets::{RibbonMode, RibbonTarget},
};
use vibemux::{
    compositor::encode_frame,
    input::{KeyCode, LeaderKey},
    services::sessions::{Exit, Sessions},
    shell::desktop::chrome::Chrome,
    shell::workflows::{sessions::*, settings::*},
};

fn settings(tier: UiTier) -> Settings {
    Settings::new(
        Preview {
            ribbon: RibbonMode::AutoHide,
            dock: DockMode::Always,
            leader: LeaderKey::CtrlB,
            reduce_motion: false,
            theme: Appearance::Dark,
            mouse: true,
            slim: true,
            broadcast: false,
            tier,
        },
        Terminal::default(),
    )
}

fn frame(name: &str, l: UiLang, tier: UiTier, draw: impl FnOnce(Rect, &mut Buffer)) -> String {
    let a = Rect::new(0, 0, 120, if name.starts_with("13") { 14 } else { 36 });
    let mut b = Buffer::empty(a);
    draw(a, &mut b);
    let ansi = encode_frame(None, &b, tier);
    if tier == UiTier::T0 {
        for c in &b.content {
            for color in [c.fg, c.bg, c.underline_color] {
                assert!(!matches!(color, ratatui_core::style::Color::Rgb(..)));
            }
        }
        let output = String::from_utf8_lossy(&ansi);
        assert!(!output.contains("38;2;") && !output.contains("48;2;"));
    }
    export(name, l, tier, &b, &ansi);
    b.content.iter().map(|c| c.symbol()).collect()
}

// Terminal content from the desktop mockup; both overlays receive the same live buffer.
#[rustfmt::skip]
const CODE: &[&[(&str, Color)]] = &[
    &[("use ", PINK), ("std::net::TcpListener;", TXT)],
    &[("", TXT)],
    &[("pub fn ", PINK), ("main", BLUE), ("() -> ", TXT), ("Result", TEAL), ("<()> {", TXT)],
    &[("    let ", PINK), ("cfg = ", TXT), ("Config", TEAL), ("::load(", TXT), ("\"app.toml\"", GREEN), (")?;", TXT)],
    &[("    let ", PINK), ("listener = ", TXT), ("TcpListener", TEAL), ("::bind(cfg.addr)?;", TXT)],
    &[("    ", TXT), ("// accept loop, one task per client", DIM)],
    &[("    for ", PINK), ("stream ", TXT), ("in ", PINK), ("listener.incoming() {", TXT)],
    &[("        ", TXT), ("spawn", BLUE), ("(handle(stream?));", TXT)],
    &[("    }", TXT)],
    &[("    ", TXT), ("Ok", TEAL), ("(())", TXT)],
    &[("}", TXT)],
    &[("", TXT)],
    &[("fn ", PINK), ("handle", BLUE), ("(s: ", TXT), ("TcpStream", TEAL), (") -> ", TXT), ("Task", TEAL), (" {", TXT)],
    &[("    ", TXT), ("Task", TEAL), ("::new(", TXT), ("async move ", PINK), ("{", TXT)],
    &[("        let ", PINK), ("req = ", TXT), ("read_request", BLUE), ("(&s).await?;", TXT)],
    &[("        ", TXT), ("route", BLUE), ("(req).await", TXT)],
    &[("    })", TXT)],
    &[("}", TXT)],
];
#[rustfmt::skip]
const TESTS: &[&[(&str, Color)]] = &[
    &[("$ ", DIM), ("cargo test", TXT)],
    &[("   Compiling ", GREEN), ("app v0.4.0", TXT)],
    &[("    Finished ", GREEN), ("test profile in 6.12s", TXT)],
    &[("running 124 tests", TXT)],
    &[("test api::login ... ", TXT), ("ok", GREEN)],
    &[("test api::logout ... ", TXT), ("ok", GREEN)],
    &[("test db::pool ... ", TXT), ("ok", GREEN)],
    &[("test db::retry ... ", TXT), ("FAILED", RED)],
    &[("test router::match ... ", TXT), ("ok", GREEN)],
    &[("", TXT)],
    &[("failures: db::retry", RED)],
    &[("test result: ", TXT), ("FAILED", RED), (". 123 passed; 1 failed", TXT)],
];
#[rustfmt::skip]
const LOGS: &[&[(&str, Color)]] = &[
    &[("14:32:01 ", DIM), ("GET  ", BLUE), ("/health      ", TXT), ("200", GREEN)],
    &[("14:32:02 ", DIM), ("GET  ", BLUE), ("/users       ", TXT), ("200", GREEN)],
    &[("14:32:04 ", DIM), ("POST ", AMBER), ("/login       ", TXT), ("401", RED)],
    &[("14:32:04 ", DIM), ("POST ", AMBER), ("/login       ", TXT), ("200", GREEN)],
    &[("14:32:07 ", DIM), ("GET  ", BLUE), ("/orders?p=2  ", TXT), ("200", GREEN)],
    &[("14:32:09 ", DIM), ("GET  ", BLUE), ("/orders?p=3  ", TXT), ("200", GREEN)],
    &[("14:32:11 ", DIM), ("PUT  ", AMBER), ("/orders/77   ", TXT), ("204", GREEN)],
    &[("14:32:15 ", DIM), ("GET  ", BLUE), ("/health      ", TXT), ("200", GREEN)],
];

fn paint(tier: UiTier, fg: Color, bg: Color) -> Style {
    if tier == UiTier::T3 {
        Style::default().fg(fg).bg(bg)
    } else {
        Style::default()
    }
}
fn desktop(tier: UiTier, l: UiLang, b: &mut Buffer) {
    let style = |fg| paint(tier, fg, PANEL);
    b.set_style(b.area, style(TXT));
    b.set_style(Rect::new(0, 0, 120, 1), paint(tier, TXT, BAR));
    let mut bar = |x, t: &str, col, bold| {
        let mut st = paint(tier, col, BAR);
        if bold {
            st = st.add_modifier(Modifier::BOLD)
        }
        b.set_string(x, 0, t, st);
    };
    bar(1, "≡", ACC, true);
    bar(3, l.tr("Ctrl+B — menu", "Ctrl+B — меню"), DIM, false);
    bar(38, "◉", ACC, false);
    bar(40, "1 editor", TXT, true);
    bar(51, "○ 2 tests", DIM, false);
    bar(61, "●", AMBER, false);
    bar(65, "○ 3 logs", DIM, false);
    bar(76, "○ 4 notes", DIM, false);
    bar(86, "!", RED, true);
    bar(90, "+", DIM, false);
    bar(
        96,
        l.tr("app · 2 clients · 14:32", "app · 2 клиента · 14:32"),
        DIM,
        false,
    );
    for (r, icon, title, path, badge, lines) in [
        (
            Rect::new(0, 1, 72, 35),
            "◆",
            "nvim",
            "~/src/app/main.rs",
            None,
            CODE,
        ),
        (
            Rect::new(72, 1, 48, 18),
            "▸",
            "cargo test",
            "~/src/app",
            Some(("✕ 1", RED)),
            TESTS,
        ),
        (
            Rect::new(72, 19, 48, 17),
            "≡",
            "tail -f",
            "logs/api.log",
            Some(("●", AMBER)),
            LOGS,
        ),
    ] {
        let active = r.x == 0;
        Chrome {
            active,
            icon,
            title,
            path,
            floating: false,
            fixed: false,
        }
        .render_with_badge(tier, l, r, b, badge);
        for (i, line) in lines.iter().enumerate() {
            let mut x = r.x + 2;
            for &(part, fg) in *line {
                let ink = if active {
                    fg
                } else {
                    // The sample rounds half-channel values toward the panel.
                    mix_color(fg, PANEL, 0.250_001)
                };
                b.set_string(x, r.y + 1 + i as u16, part, style(ink));
                x += part.len() as u16;
            }
        }
    }
}
#[test]
fn dual_settings() {
    for l in [UiLang::Ru, UiLang::En] {
        for tier in [UiTier::T3, UiTier::T0] {
            let mut s = settings(tier);
            assert!(s.receipt(LeaderKey::CtrlB.key()));
            assert!(!s.receipt(LeaderKey::F12.key()));
            assert!(s.audit(&[]).errors.is_empty());
            assert!(!s.audit(&[&[LeaderKey::F12.key()]]).errors.is_empty());
            let page = frame("09-settings-page", l, tier, |a, b| {
                s.page(l, "L1", &[], a, b)
            });
            for text in [
                l.tr("Settings ▸ Keys ▸ Leader", "Настройки ▸ Клавиши ▸ Вход"),
                l.tr("Key check", "Проверка клавиши"),
                l.tr("Terminal delivers", "Терминал доставляет"),
                l.tr(
                    "default · ~/.config/vibemux/vibemux.conf does not set it",
                    "по умолчанию · ~/.config/vibemux/vibemux.conf не задаёт",
                ),
            ] {
                assert!(page.contains(text), "{text}");
            }
            for id in ["0 Настройки", "0 Settings", "s7", "L1"] {
                assert!(!page.contains(id));
            }
            let ribbon = frame("10-ribbon-settings", l, tier, |a, b| {
                desktop(tier, l, b);
                let hits = s.ribbon(l, a, b);
                assert!(
                    hits.iter()
                        .any(|(target, _)| *target == RibbonTarget::Command(5))
                );
            });
            for text in [
                l.tr("All settings…", "Все настройки…"),
                l.tr("System", "Как в системе"),
                "tail -f",
            ] {
                assert!(ribbon.contains(text));
            }
            assert_eq!(
                s.command(RibbonTarget::Command(5)),
                Some(SettingsIntent::OpenPage)
            );
            s.activate(Setting::Theme);
            assert_eq!(s.draft.theme, Appearance::Light);
            assert_eq!(s.draft.tier, tier);
            s.selected = Setting::Dock;
            for (mode, title) in [
                (DockMode::Always, l.tr("Always", "Всегда")),
                (DockMode::Hide, l.tr("Hide", "Скрывать")),
                (DockMode::Off, l.tr("Off", "Выкл.")),
            ] {
                assert_eq!(s.draft.dock, mode);
                let a = Rect::new(0, 0, 120, 36);
                let mut b = Buffer::empty(a);
                s.page(l, "", &[], a, &mut b);
                let labels: String = b.content.iter().map(|c| c.symbol()).collect();
                assert!(labels.contains(title));
                assert!(matches!(
                    s.command(RibbonTarget::Command(1)),
                    Some(SettingsIntent::Preview(Setting::Dock, _))
                ));
            }
            s.selected = Setting::Grids;
            assert_eq!(s.activate(s.selected), SettingsIntent::OpenGridEditor);
        }
    }
}
#[test]
fn running_only_and_return() {
    let id = SessionId(7);
    let size = Size {
        cols: 120,
        rows: 36,
    };
    let small = Size { cols: 80, rows: 24 };
    let mut h = Sessions::default();
    h.detach(id, size);
    h.exited(
        id,
        Exit {
            pane: PaneId(3),
            code: Some(101),
        },
    );
    let history = h.attach(id, size).unwrap();
    let split = [
        Rect::new(0, 0, 72, 36),
        Rect::new(72, 0, 48, 22),
        Rect::new(72, 22, 48, 14),
    ];
    let three = [
        Rect::new(0, 0, 40, 36),
        Rect::new(40, 0, 40, 36),
        Rect::new(80, 0, 40, 36),
    ];
    let one = [Rect::new(0, 0, 120, 36)];
    let desk = |windows| Desktop {
        name: "",
        size,
        windows,
    };
    for l in [UiLang::Ru, UiLang::En] {
        for tier in [UiTier::T3, UiTier::T0] {
            let activity = l.tr(
                "since then: output in 3 windows · 1 bell · 1 failed",
                "с тех пор: вывод в 3 окнах · 1 звонок · 1 упал",
            );
            let rows = [
                Running {
                    id,
                    name: "app",
                    path: "~/src/app",
                    clients: &[],
                    detached_since: l.tr(
                        " · detached 2 h 14 min ago",
                        " · отключились 2 ч 14 мин назад",
                    ),
                    activity,
                    desktops: &[desk(&split), desk(&three), desk(&one)],
                },
                Running {
                    id: SessionId(8),
                    name: "infra",
                    path: "~/ops/infra",
                    clients: &["212×58 · ssh"],
                    detached_since: "",
                    activity: l.tr(
                        "active now · terraform plan 4:12",
                        "активен сейчас · terraform plan идёт 4:12",
                    ),
                    desktops: &[desk(&one), desk(&split)],
                },
            ];
            let mut picker = SessionPicker::default();
            picker.host_status = l
                .tr(
                    "· host vibemux · up 3 days",
                    "· хост vibemux · работает 3 дня",
                )
                .into();
            picker.folder = "~/src/vibevm".into();
            picker.name = "vibevm".into();
            picker.grid = l.tr("Code and tests ▾", "Код и тесты ▾").into();
            let page = frame("11-sessions", l, tier, |a, b| {
                picker.render(&rows, l, tier, a, b)
            });
            for text in [
                "app",
                "infra",
                "212×58 · ssh",
                activity,
                l.tr("New session", "Новая сессия"),
            ] {
                assert!(page.contains(text), "{text}");
            }
            for text in ["$7", "МОЖНО ВОССТАНОВИТЬ", "RESTORABLE"] {
                assert!(!page.to_uppercase().contains(text));
            }
            assert_eq!(
                picker.key(KeyCode::Char('V'), &rows),
                Some(SessionIntent::Attach {
                    id,
                    view_only: true
                })
            );
            picker.key(KeyCode::Down, &rows);
            picker.key(KeyCode::Down, &rows);
            assert_eq!(picker.key(KeyCode::Enter, &rows), Some(SessionIntent::New));
            let events = [
                (
                    "tail -f",
                    Event::Output(l.tr("output: 1 412 lines", "вывод: 1 412 строк")),
                ),
                ("cargo test", Event::Exit(0)),
                (
                    "notes",
                    Event::Bell(l.tr("bell at 13:02", "звонок в 13:02")),
                ),
                (
                    "cargo build --release",
                    Event::Finished(l.tr("done · 3 min 40 s", "готово · 3 мин 40 с")),
                ),
            ];
            assert!(!history.resize_adapted);
            let card = |hist, sz| ReturnCard {
                history: hist,
                size: sz,
                session: "app",
                away: l.tr(
                    "away 2 h 14 min · disconnected at 12:18",
                    "вас не было 2 ч 14 мин · связь прервалась в 12:18",
                ),
                events: &events,
                lang: l,
                tier,
            };
            let text = frame("12-welcome-back", l, tier, |a, b| {
                desktop(tier, l, b);
                card(&history, size).render(a, b)
            });
            for name in [
                "101",
                "Ctrl+B ↓",
                "nvim",
                l.tr("Welcome back to app", "С возвращением в app"),
            ] {
                assert!(text.contains(name));
            }
            assert!(!text.contains("%3"));
            h.detach(id, size);
            let adapted = h.attach(id, small).unwrap();
            let a = Rect::new(0, 0, 80, 24);
            let mut b = Buffer::empty(a);
            card(&adapted, small).render(a, &mut b);
            assert!(
                b.content
                    .iter()
                    .map(|c| c.symbol())
                    .collect::<String>()
                    .contains("80×24")
            );
            let mut summary = Detached {
                lang: l,
                name: "app\n",
                desktops: 3,
                windows: 7,
                ssh_host: None,
            };
            let local = summary.to_string();
            assert_eq!(local.lines().count(), 2);
            assert!(!local.contains("ssh") && !local.contains(" ."));
            assert!(local.ends_with(": vibemux"));
            summary.ssh_host = Some("box");
            let outer = frame("13-detached", l, tier, |_, b| {
                b.set_style(b.area, paint(tier, TXT, BG));
                for y in [1, 6] {
                    b.set_string(1, y, "~/src/app ", paint(tier, TEAL, BG));
                    b.set_string(11, y, "main ", paint(tier, PINK, BG));
                    b.set_string(16, y, "❯ ", paint(tier, ACC, BG));
                }
                b.set_string(18, 1, "vibemux", paint(tier, TXT, BG));
                b.set_string(18, 6, "▏", paint(tier, ACC, BG));
                summary.render(tier, Rect::new(1, 3, 119, 2), b);
            });
            assert!(outer.contains("ssh box -t vibemux"));
            assert!(outer.contains(l.tr("Detached from app.", "Отключено от app.")));
        }
    }
}

fn export(name: &str, l: UiLang, t: UiTier, b: &Buffer, bytes: &[u8]) {
    use std::{env, fs, path::PathBuf};
    let file = format!("{name}-{}-{t:?}.ansi", l.tr("en", "ru"));
    let ansi = std::str::from_utf8(bytes).unwrap();
    let text: String = b.content.iter().map(|c| c.symbol()).collect();
    if l == UiLang::En {
        assert!(
            !ansi.chars().any(|c| (0x400..=0x4ff).contains(&(c as u32))),
            "{file}: {text}"
        );
    }
    if t == UiTier::T0 {
        assert!(!ansi.contains("38;2;") && !ansi.contains("48;2;"), "{file}");
        if name == "12-welcome-back" {
            assert!(text.contains("┏ x _ +"), "{file}");
        }
    }
    let lower = text.to_lowercase();
    for term in [
        "в новое окно терминала",
        "move to new terminal window",
        "можно восстановить",
        "restorable",
        concat!("or", "ca"),
        concat!("oc", "kl"),
    ] {
        assert!(!lower.contains(term), "{file}: {term}");
    }
    let write = |dir: PathBuf| {
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(&file), bytes).unwrap();
    };
    if l == UiLang::Ru
        && t == UiTier::T3
        && let Some(dir) = env::var_os("VIBEMUX_EARLY_FRAMES_DIR")
    {
        write(dir.into());
    }
    if let Some(dir) = env::var_os("VIBEMUX_FIXTURE_MATRIX_DIR") {
        write(dir.into());
    } else {
        let dir = env::temp_dir().join(format!("vibemux-{}-{file}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        write(dir.clone());
        fs::remove_file(dir.join(file)).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}

#[cfg(unix)]
#[test]
fn settings_cli_shows_saved_motion_on_fresh_and_existing_sessions() {
    use std::{
        fs,
        io::Write,
        process::{Command, Stdio},
    };
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let home = root.join("user");
    fs::create_dir(&home).unwrap();
    for enabled in [true, false] {
        let run = |socket: &str, locale: &str, command: &str, keys: &[u8]| {
            let mut child = Command::new(env!("CARGO_BIN_EXE_vibemux"))
                .current_dir(root)
                .env_clear()
                .env("HOME", root)
                .env("VIBE_SETTINGS", &home)
                .env("SHELL", "/bin/sh")
                .env("PATH", "/usr/bin:/bin")
                .env("LC_ALL", locale)
                .arg("-S")
                .arg(root.join(format!("run/{socket}-{enabled}.sock")))
                .arg(command)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            child.stdin.take().unwrap().write_all(keys).unwrap();
            child.wait_with_output().unwrap()
        };
        // Appearance: Theme -> Ribbon -> Dock -> Reduce motion, then save.
        let edit = run("edit", "en_US.UTF-8", "settings", b"\x1b[B\x1b[B\x1b[B\r");
        let stop = run("edit", "C", "kill-server", &[]);
        assert!(edit.status.success(), "{edit:?}");
        assert!(stop.status.success(), "{stop:?}");
        let fresh = run("read", "en_US.UTF-8", "settings", &[]);
        let existing = run("read", "ru_RU.UTF-8", "settings", &[]);
        let stopped = run("read", "C", "kill-server", &[]);
        for (out, title, label, value) in [
            (
                fresh,
                "Settings ▸ Appearance",
                "Reduce motion",
                if enabled { "On" } else { "Off" },
            ),
            (
                existing,
                "Настройки ▸ Внешний вид",
                "Меньше движения",
                if enabled { "Вкл." } else { "Выкл." },
            ),
        ] {
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            let mut term = vibe_mux::term::Terminal::new(120, 36, 0);
            term.feed(&out.stdout);
            let text = term.grid().screen_copy(false);
            assert!(
                text.contains(title)
                    && text
                        .lines()
                        .any(|row| row.contains(label) && row.trim_end().ends_with(value)),
                "{text}"
            );
        }
        assert!(
            stopped.status.success(),
            "{}",
            String::from_utf8_lossy(&stopped.stderr)
        );
    }
}
