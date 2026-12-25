use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
};
use std::time::{Duration, Instant};
use vibe_mux::protocol::WindowId;
use vibe_tui_kit::{UiLang, UiTier};
use vibe_tui_kit::{
    theme::{mix_color, palette::*},
    widgets::WindowFrame,
};
use vibemux::{
    compositor::{CompositorLayer, encode_frame},
    services::launcher::{Entry, LauncherService, Target},
    shell::nav::{
        launcher::{Details, LaunchAction, Launcher},
        search::{Intent, Item, Scope, Search},
    },
};

const TESTS: &str = "running 124 tests\ntest api::login ... ok\ntest api::logout ... ok\ntest db::pool ... ok\ntest db::retry ... FAILED\ntest router::match ... ok\n\nfailures: db::retry\ntest result: FAILED. 123 passed; 1 failed";

fn desktop(l: UiLang, t: UiTier) -> Buffer {
    let mut b = Buffer::empty(Rect::new(0, 0, 120, 36));
    let paint = |fg, bg| {
        if t == UiTier::T3 {
            Style::default().fg(fg).bg(bg)
        } else {
            Style::default()
        }
    };
    b.set_style(Rect::new(0, 0, 120, 1), paint(TXT, BAR));
    for (x, s, c, bold) in [
        (1, "≡", ACC, true),
        (3, l.tr("Ctrl+B — menu", "Ctrl+B — меню"), DIM, false),
        (38, "◉", ACC, false),
        (40, "1 editor", TXT, true),
        (51, "○ 2 tests", DIM, false),
        (61, "●", AMBER, false),
        (65, "○ 3 logs", DIM, false),
        (76, "○ 4 notes", DIM, false),
        (86, "!", RED, true),
        (90, "+", DIM, false),
        (
            96,
            l.tr("app · 2 clients · 14:32", "app · 2 клиента · 14:32"),
            DIM,
            false,
        ),
    ] {
        let mut style = paint(c, BAR);
        if bold && t == UiTier::T3 {
            style = style.add_modifier(Modifier::BOLD);
        }
        b.set_string(x, 0, s, style);
    }
    let code = "use std::net::TcpListener;\n\npub fn main() -> Result<()> {\n    let cfg = Config::load(\"app.toml\")?;\n    let listener = TcpListener::bind(cfg.addr)?;\n    // accept loop, one task per client\n    for stream in listener.incoming() {\n        spawn(handle(stream?));\n    }\n    Ok(())\n}\n\nfn handle(s: TcpStream) -> Task {\n    Task::new(async move {\n        let req = read_request(&s).await?;\n        route(req).await\n    })\n}";
    let tests = format!(
        "$ cargo test\n   Compiling app v0.4.0\n    Finished test profile in 6.12s\n{TESTS}"
    );
    let logs = "14:32:01 GET  /health      200\n14:32:02 GET  /users       200\n14:32:04 POST /login       401\n14:32:04 POST /login       200\n14:32:07 GET  /orders?p=2  200\n14:32:09 GET  /orders?p=3  200\n14:32:11 PUT  /orders/77   204\n14:32:15 GET  /health      200";
    for (r, title, badge, lines) in [
        (
            Rect::new(0, 1, 72, 35),
            "◆ nvim ~/src/app/main.rs",
            None,
            code,
        ),
        (
            Rect::new(72, 1, 48, 18),
            "▸ cargo test ~/src/app",
            Some("✕ 1"),
            tests.as_str(),
        ),
        (
            Rect::new(72, 19, 48, 17),
            "≡ tail -f logs/api.log",
            Some("●"),
            logs,
        ),
    ] {
        let active = r.x == 0;
        b.set_style(r, paint(TXT, PANEL));
        WindowFrame {
            tier: t,
            active,
            title,
            lock_badge: badge,
        }
        .render_with_hits(r, &mut b);
        for (y, line) in (r.y + 1..r.bottom() - 1).zip(lines.lines()) {
            let fg = if active {
                TXT
            } else {
                mix_color(TXT, PANEL, 0.25)
            };
            b.set_string(r.x + 2, y, line, paint(fg, PANEL));
        }
    }
    if t == UiTier::T3 {
        for y in 1..36 {
            for x in 0..72 {
                if y == 1 || y == 35 || x == 0 || x == 71 {
                    b[(x, y)].modifier.remove(Modifier::BOLD);
                }
            }
        }
        for (x, y, title, path, active) in [
            (0, 1, "◆ nvim ", "~/src/app/main.rs ", true),
            (72, 1, "▸ cargo test ", "~/src/app ", false),
            (72, 19, "≡ tail -f ", "logs/api.log ", false),
        ] {
            for i in [1, 3, 5, 7] {
                b[(x + i, y)].set_fg(TXT);
            }
            let mut style = paint(if active { ACC } else { DIM }, PANEL);
            if active {
                style = style.add_modifier(Modifier::BOLD);
            }
            let (xx, _) = b.set_stringn(x + 8, y, title, 32, style);
            b.set_string(xx, y, path, paint(if active { DIM } else { FAINT }, PANEL));
        }
        for (x, y, n, c) in [
            (115, 1, 3, RED),
            (117, 19, 1, AMBER),
            (74, 2, 1, mix_color(DIM, PANEL, 0.25)),
            (6, 11, 2, TEAL),
            (6, 15, 4, TEAL),
            (2, 2, 4, PINK),
            (2, 4, 7, PINK),
            (9, 4, 4, BLUE),
            (2, 5, 8, PINK),
            (2, 6, 8, PINK),
            (6, 7, 35, DIM),
            (2, 8, 8, PINK),
            (2, 14, 3, PINK),
            (5, 14, 6, BLUE),
            (2, 16, 12, PINK),
            (74, 3, 13, mix_color(GREEN, PANEL, 0.25)),
        ] {
            b.set_style(Rect::new(x, y, n, 1), paint(c, PANEL));
        }
    }
    b
}

#[test]
fn replay_mockups() {
    variants(replay_variant);
}
fn replay_variant(l: UiLang, t: UiTier) {
    let capture = |s: &Search, name: &str| {
        let b = s.compose(desktop(l, t), t, l);
        assert_eq!(b[(1, 0)].symbol(), "≡");
        export(name, l, t, &b);
        if t == UiTier::T0 {
            return;
        }
        assert_eq!(b[(1, 0)].fg, mix_color(ACC, BAR, 0.65));
        assert!(
            b.content
                .iter()
                .any(|c| c.fg == BG && c.bg == ACC && c.modifier.contains(Modifier::BOLD))
        );
    };
    let mut s = Search::default();
    let window = |intent, name: &str, preview: &str| Item {
        name: name.into(),
        preview: preview.into(),
        intent,
    };
    let items = [
        window(
            Intent::Window(WindowId(2)),
            l.tr(
                "cargo test\tDesktop 2 · tests\t~/src/app",
                "cargo test\tСтол 2 · tests\t~/src/app",
            ),
            TESTS,
        ),
        window(
            Intent::Window(WindowId(3)),
            l.tr("tail -f\tDesktop 3 · logs", "tail -f\tСтол 3 · logs"),
            "retry",
        ),
        window(
            Intent::WindowText(WindowId(2)),
            l.tr(
                "test db::retry ... FAILED\tcargo test · line 412",
                "test db::retry ... FAILED\tcargo test · стр. 412",
            ),
            TESTS,
        ),
        window(
            Intent::WindowText(WindowId(1)),
            "fn retry_with_backoff(\tnvim · db.rs:88",
            "retry",
        ),
    ];
    let mut items = Vec::from(items);
    items.push(Item {
        name: l
            .tr("Restart window\tCtrl+B R", "Перезапустить окно\tCtrl+B R")
            .into(),
        preview: "retry".into(),
        intent: Intent::Command(vibemux::input::ShellAction::RibbonAction("restart")),
    });
    s.set(Scope::All, "retry", &items, l);
    capture(&s, "06-search");
    s.set(Scope::Text, "backoff", &items, l);
    assert_eq!(s.activate(), Some(Intent::Window(WindowId(1))));
    let mut entries = vec![];
    let mut recents = std::collections::HashMap::new();
    for (i, name) in [
        "nvim",
        "lazygit",
        "htop",
        "k9s",
        "mc",
        "psql",
        "python3",
        "btop",
        "gitui",
        "yazi",
        "zellij",
        "helix",
        "lazydocker",
        "ripgrep",
        "bat",
        "fd",
        "fzf",
        "delta",
        "exa",
        "jq",
        "zoxide",
        "tig",
        "ncdu",
        "ranger",
        "tmux",
        "mutt",
        "vim",
        "less",
        "top",
        "w3m",
        "git",
        "gh",
        "cargo watch -x test",
    ]
    .into_iter()
    .enumerate()
    {
        let last = match name {
            "lazygit" => Some(l.tr("desktop 1 · 10 min ago", "стол 1 · 10 мин назад")),
            "cargo watch -x test" => Some(l.tr("desktop 2 · 1 hr ago", "стол 2 · 1 ч назад")),
            "htop" => Some(l.tr("desktop 3 · yesterday", "стол 3 · вчера")),
            "k9s" => Some(l.tr("desktop 4 · yesterday", "стол 4 · вчера")),
            _ => None,
        };
        if let Some(v) = last {
            recents.insert(name.to_owned(), v.to_owned());
        }
        entries.push(Entry {
            key: name.into(),
            name: name.into(),
            terminal: true,
            favorite: i < 7,
            last_started: last.map(|_| {
                match name {
                    "lazygit" => "2026-12-25T14:22",
                    "cargo watch -x test" => "2026-12-25T13:32",
                    "htop" => "2026-12-24T11:00",
                    _ => "2026-12-24T10:00",
                }
                .into()
            }),
            target: Target::Installed,
        });
    }
    s.launcher = Launcher::from_snapshot(entries.into());
    for name in [
        "htop",
        "mc",
        "psql",
        "python3",
        "tig",
        "ncdu",
        "ranger",
        "tmux",
        "mutt",
        "vim",
        "less",
        "top",
        "w3m",
        "git",
        "gh",
        "cargo watch -x test",
    ] {
        s.launcher.providers.insert(
            name.into(),
            match name {
                "psql" => "Homebrew",
                "tig" => l.tr("system · apt", "система · apt"),
                "git" | "gh" => l.tr("system · PATH", "система · PATH"),
                _ => "system",
            }
            .into(),
        );
    }
    s.launcher.usage.insert(
        "lazygit".into(),
        l.tr("23 · last used yesterday", "23 · последний вчера")
            .into(),
    );
    s.launcher.alternate_versions.insert(
        "lazygit".into(),
        l.tr("0.43.0 · slot lazygit@0.43", "0.43.0 · слот lazygit@0.43")
            .into(),
    );
    s.launcher.recent_labels = recents;
    s.launcher
        .recent_commands
        .insert("k9s".into(), "k9s --context prod".into());
    s.launcher.updates.insert("lazygit".into(), "0.45.0".into());
    s.launcher
        .updates
        .insert("lazydocker".into(), "0.24".into());
    for (key, glyph) in [("lazygit", 'g'), ("gitui", 'u'), ("lazydocker", 'd')] {
        s.launcher.accelerators.insert(key.into(), glyph);
    }
    s.launcher.path_commands = Some("2 314".into());
    for (name, version) in [
        ("lazygit", "0.44.1"),
        ("btop", "1.4.0"),
        ("gitui", "0.26.3"),
        ("yazi", "0.4.2"),
        ("zellij", "0.41"),
        ("helix", "24.07"),
        ("lazydocker", "0.23 ↑"),
        ("ripgrep", l.tr("command", "команда")),
        ("tig", ""),
        ("gh", ""),
    ] {
        let description = match name {
            "lazygit" => l.tr(
                "Git terminal UI: commits, branches,\nrebase and stash in one window.",
                "Терминальный интерфейс для Git: коммиты,\nветки, rebase и stash в одном окне.",
            ),
            "tig" | "gh" => "git",
            _ => "",
        };
        s.launcher.details.insert(
            name.into(),
            Details {
                version: Some(version.into()),
                tui: name != "gh",
                description: description.into(),
            },
        );
    }
    s.set(Scope::Launch, "", &[], l);
    s.step(1);
    capture(&s, "17-launcher-home");
    let related = [
        window(
            Intent::Window(WindowId(2)),
            l.tr(
                "git log --graph\tdesktop 2 · tests",
                "git log --graph\tстол 2 · tests",
            ),
            "",
        ),
        Item {
            name: l
                .tr("Git and tests\t3 slots", "Git и тесты\t3 слота")
                .into(),
            preview: String::new(),
            intent: Intent::Grid("tests".into()),
        },
    ];
    s.set(Scope::Launch, "git", &related, l);
    capture(&s, "18-launcher-search");
    s.tab();
    capture(&s, "19-launcher-actions");
}

fn fixture() -> (Search, Vec<Item>) {
    let mut search = Search::default();
    let entries = ["GitUI", "git", "Git Desktop"].map(|name| Entry {
        key: name.into(),
        name: name.into(),
        terminal: name != "Git Desktop",
        favorite: name == "GitUI",
        last_started: (name == "git").then(|| "2026-12-01".into()),
        target: Target::Installed,
    });
    search.launcher = Launcher::from_snapshot(entries.into());
    search.launcher.details.insert(
        "GitUI".into(),
        Details {
            version: Some("0.27".into()),
            tui: true,
            description: "git status / git diff".into(),
        },
    );
    let items = vec![
        Item {
            name: "Git log".into(),
            preview: "  $ git log --oneline".into(),
            intent: Intent::Window(WindowId(7)),
        },
        Item {
            name: "Git review".into(),
            preview: "  diff / git status".into(),
            intent: Intent::Grid("review".into()),
        },
    ];
    (search, items)
}

fn frame(search: &Search, l: UiLang, t: UiTier, name: &str) -> String {
    let layer = search.surface(120, 36, t, l);
    assert_eq!(layer.layer, CompositorLayer::Overlay);
    assert_eq!(layer.exclusive_zone, Default::default());
    if t == UiTier::T0 {
        for c in &layer.cells.content {
            assert!(
                [c.fg, c.bg, c.underline_color]
                    .iter()
                    .all(|color| !matches!(color, Color::Rgb(..)))
            );
        }
    }
    assert!(layer.opacity_dim);
    let b = search.compose(desktop(l, t), t, l);
    let ansi = encode_frame(None, &b, t);
    if t == UiTier::T0 {
        assert!(!String::from_utf8_lossy(&ansi).contains("8;2;"));
    }
    if name == "06-search" {
        assert!(b.content.chunks(120).any(|line| {
            line[60..]
                .iter()
                .any(|c| c.symbol() == "g" && c.modifier.contains(Modifier::BOLD))
        }));
    }
    b.content.iter().map(|c| c.symbol()).collect()
}

#[test]
fn localized_overlays() {
    for l in [UiLang::Ru, UiLang::En] {
        for t in [UiTier::T3, UiTier::T0] {
            let (mut s, items) = fixture();
            s.set(Scope::All, "git", &items, l);
            let text = frame(&s, l, t, "06-search");
            assert!(
                text.split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .contains(l.tr(
                        "All Launch Windows Desktops Commands Grids Text Settings",
                        "Всё Запуск Окна Столы Команды Сетки Текст Настройки"
                    ))
            );
            assert_eq!(s.surface(84, 26, t, l).rect.width, 84);
            s.step(1);
            assert_eq!(s.activate(), Some(Intent::Grid("review".into())));
            s.set(Scope::Launch, "", &items, l);
            let text = frame(&s, l, t, "17-launcher-home");
            for label in [
                "GitUI",
                "◆ vibe",
                l.tr("FAVORITES", "ИЗБРАННОЕ"),
                l.tr("RECENT", "НЕДАВНИЕ"),
                l.tr("show all", "показать все"),
            ] {
                assert!(text.contains(label));
            }
            assert!(!text.contains("Git Desktop"));
            s.set(Scope::Launch, "GIT", &items, l);
            let text = frame(&s, l, t, "18-launcher-search");
            for label in [
                "TUI",
                "tui",
                l.tr("command", "команда"),
                "vibe 0.27",
                "Git log",
                "Git review",
            ] {
                assert!(text.contains(label));
            }
            s.tab();
            let text = frame(&s, l, t, "19-launcher-actions");
            for forbidden in [
                "Установить из реестра",
                "Тип запуска",
                "Install from registry",
                "Launch type",
            ] {
                assert!(!text.contains(forbidden));
            }
            for action in LaunchAction::choices(true) {
                assert!(text.contains(action.label(l)));
                assert_eq!(s.activate(), Some(Intent::Launch("GitUI".into(), action)));
                s.step(1);
            }
        }
    }
}

#[test]
fn toggle_graphical_apps() {
    let (mut s, items) = fixture();
    for visible in [false, true, false] {
        s.set(Scope::Launch, "", &items, UiLang::En);
        let layer = s.surface(120, 36, UiTier::T3, UiLang::En);
        let text: String = layer.cells.content.iter().map(|c| c.symbol()).collect();
        assert_eq!(text.contains("GUI"), visible);
        s.launcher.toggle(None);
    }
}

#[test]
fn gallery_does_not_wait_for_discovery() {
    let mut service = LauncherService::new(Default::default(), Default::default(), || {
        std::thread::sleep(Duration::from_millis(300));
        vec![]
    });
    let mut search = Search::default();
    let start = Instant::now();
    search.launcher = Launcher::open(&mut service);
    search.set(Scope::Launch, "", &[], UiLang::Ru);
    let _frame = search.surface(120, 36, UiTier::T3, UiLang::Ru);
    assert!(start.elapsed() < Duration::from_millis(100));
}

fn variants(render: fn(UiLang, UiTier)) {
    for lang in [UiLang::Ru, UiLang::En] {
        for tier in [UiTier::T3, UiTier::T0] {
            render(lang, tier);
        }
    }
}

fn export(name: &str, l: UiLang, t: UiTier, b: &Buffer) {
    use std::{env, fs, path::PathBuf};
    let file = format!("{name}-{}-{t:?}.ansi", l.tr("en", "ru"));
    let bytes = encode_frame(None, b, t);
    let ansi = std::str::from_utf8(&bytes).unwrap();
    let text: String = b.content.iter().map(|c| c.symbol()).collect();
    if l == UiLang::En {
        assert!(
            !ansi.chars().any(|c| (0x400..=0x4ff).contains(&(c as u32))),
            "{file}: {text}"
        );
    }
    if t == UiTier::T0 {
        assert!(!ansi.contains("38;2;") && !ansi.contains("48;2;"), "{file}");
        assert!(text.contains("┏ x _ +"), "{file}");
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
        fs::write(dir.join(&file), &bytes).unwrap();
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
