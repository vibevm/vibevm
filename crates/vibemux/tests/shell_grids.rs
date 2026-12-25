use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
};
use vibe_mux::wm::grid::{GridPolicy, GridSpec};
use vibe_tui_kit::{
    theme::{UiLang, UiTier, mix_color, palette::*},
    widgets::WindowFrame,
};
use vibemux::{
    compositor::{Compositor, encode_frame},
    input::{KeyCode::*, KeyEvent, KeyModifiers as Mods},
    services::settings::VibemuxSettings,
    shell::workflows::{
        grid_editor::{Editor, Effect},
        grids_gallery::{Action, Gallery, Layout},
        slot_picker::SlotPicker,
    },
};

const USER: &str = r#"[vibemux]
trusted_repos=['/app']
[vibemux.grids.code]
name='Код и тесты'
tag='моя · по умолчанию'
cols=12
rows=6
slots=[
 {name='Редактор',col=0,row=0,col_span=7,row_span=4,cwd='~/src/app',start_cmd='nvim'},
 {name='Тесты',col=7,row=0,col_span=5,row_span=3,start_cmd='cargo test'},
 {name='Логи',col=7,row=3,col_span=5,row_span=2,start_cmd='tail -f logs/api.log'},
 {name='Заметки',col=4,row=2,col_span=4,row_span=3,cwd='~/notes',start_cmd='nvim todo.md'}]
[vibemux.grids.columns]
name='Три колонки'
cols=3
rows=1
slots=[{col=0,row=0,col_span=1,row_span=1,color='green'},{col=1,row=0,col_span=1,row_span=1,color='teal'},{col=2,row=0,col_span=1,row_span=1,color='blue'}]
[vibemux.grids.focus]
name='Фокус и лента'
tag='моя · есть пустоты'
cols=12
rows=6
slots=[{col=2,row=0,col_span=8,row_span=5},{col=2,row=5,col_span=8,row_span=1,color='amber'}]
[vibemux.grids.review]
name='Ревью'
cols=2
rows=1
slots=[{col=0,row=0,col_span=1,row_span=1,color='pink'},{col=1,row=0,col_span=1,row_span=1}]
"#;
const SHARED: &str = r#"[vibemux.grids.logs]
name='Сервер + 4 лога'
tag='проект app'
cols=4
rows=2
slots=[{col=0,row=0,col_span=2,row_span=2},{col=2,row=0,col_span=1,row_span=1,color='amber'},{col=3,row=0,col_span=1,row_span=1},{col=2,row=1,col_span=1,row_span=1,color='amber'},{col=3,row=1,col_span=1,row_span=1,color='amber'}]
"#;
fn settings(l: UiLang) -> VibemuxSettings {
    let localize = |src: &str| {
        let mut data = src.to_owned();
        if l == UiLang::En {
            for (ru, en) in [
                ("Код и тесты", "Code and tests"),
                ("моя · по умолчанию", "mine · default"),
                ("Редактор", "Editor"),
                ("Тесты", "Tests"),
                ("Логи", "Logs"),
                ("Заметки", "Notes"),
                ("Три колонки", "Three columns"),
                ("Фокус и лента", "Focus and ribbon"),
                ("моя · есть пустоты", "mine · has gaps"),
                ("Ревью", "Review"),
                ("Сервер + 4 лога", "Server + 4 logs"),
                ("проект app", "app project"),
            ] {
                data = data.replace(ru, en);
            }
        }
        data
    };
    VibemuxSettings::load(&localize(USER), &localize(SHARED), "", "/app").unwrap()
}
fn frame() -> Buffer {
    Buffer::empty(Rect::new(0, 0, 120, 36))
}
#[test]
fn gallery() {
    variants(gallery_variant);
}
fn gallery_variant(l: UiLang, t: UiTier) {
    let mut list = Gallery::load_in(&settings(l), l);
    assert_eq!(list.grids.len(), 8);
    assert_eq!(list.grids[3].spec.id, "logs");
    let mut b = frame();
    list.render(&mut b, t, 2, "tests");
    export("07a-grid-gallery", l, t, &b);
    if t == UiTier::T0 {
        return;
    }
    let tag: String = (32..56).map(|x| b[(x, 33)].symbol()).collect();
    assert_eq!(
        tag,
        l.tr("built-in · even-horizon…", "встроенная · even-horiz…")
    );
    assert_eq!(b[(79, 9)].symbol(), "╯");
    assert_eq!(b[(79, 10)].symbol(), " ");
    let c = &b[(3, 35)];
    assert_eq!((c.fg, c.bg, c.modifier), (BG, ACC, Modifier::BOLD));
    list.key(Down);
    assert!(matches!(list.key(Enter),Some(Action::Apply(g)) if g.id=="logs"));
    assert!(matches!(list.key(Char('d')),Some(Action::Edit(l)) if l.spec.id!="logs"));
    let restricted = VibemuxSettings::load("", SHARED, "", "/app").unwrap();
    assert!(
        !Gallery::load(&restricted)
            .grids
            .iter()
            .any(|g| g.spec.id == "logs")
    );
}
fn editor(l: UiLang) -> Editor {
    let mut e = Editor::new_in(Gallery::load_in(&settings(l), l).grids.remove(0), l).unwrap();
    e.key(KeyEvent::new(Left, Mods::CONTROL));
    assert_eq!(e.layout().spec.slots[3].col, 3);
    e
}
#[test]
fn draw_resize_save() {
    variants(draw_resize_save_variant);
}
fn draw_resize_save_variant(l: UiLang, t: UiTier) {
    let mut e = editor(l);
    let mut b = frame();
    let a = b.area;
    e.down(a, 4, 24, false);
    e.drag(a, 22, 32);
    e.render(&mut b, t);
    export("07b-grid-editor-draw", l, t, &b);
    assert_eq!(b[(2, 23)].symbol(), "┆");
    e.up();
    let s = &e.layout().spec.slots[4];
    assert_eq!((s.col_span, s.row_span), (3, 2));
    e.down(a, 23, 33, false);
    e.drag(a, 30, 33);
    e.up();
    assert_eq!(e.layout().spec.slots[4].col_span, 4);
    e.key(KeyEvent::new(Char('z'), Mods::CONTROL));
    assert_eq!(e.layout().spec.slots[4].col_span, 3);
    let mut prefs = settings(l);
    let Some(Effect::Save(l)) = e.key(KeyEvent::new(Char('s'), Mods::CONTROL)) else {
        panic!()
    };

    l.save(&mut prefs).unwrap();
    let saved = Layout::from_settings("code", &prefs.effective().grids["code"]).unwrap();
    assert_eq!(saved.spec, l.spec);
    assert_eq!(saved.labels, l.labels);
}
#[test]
fn keys() {
    variants(keys_variant);
}
fn keys_variant(l: UiLang, t: UiTier) {
    let mut e = editor(l);
    let mut b = frame();
    for (count, k, m) in [
        (8, Right, Mods::NONE),
        (5, Down, Mods::NONE),
        (3, Right, Mods::SHIFT),
    ] {
        for _ in 0..count {
            e.key(KeyEvent::new(k, m));
        }
    }
    e.render(&mut b, t);
    export("07c-grid-editor-keys", l, t, &b);
    assert_eq!(b[(58, 28)].symbol(), "┏");
    for k in [Enter, Char('['), Left] {
        e.key(KeyEvent::new(k, Mods::NONE));
    }
    e.key(KeyEvent::new(Left, Mods::SHIFT));
    let s = &e.layout().spec.slots[4];
    assert_eq!(
        (s.col, s.row, s.col_span, s.row_span, s.z_order),
        (7, 5, 3, 1, 3)
    );
    e.key(KeyEvent::new(Delete, Mods::NONE));
    assert_eq!(e.layout().spec.slots.len(), 4);
    assert!(!e.dimensions(13, 1));
    assert!(e.dimensions(12, 8));
}
#[test]
fn move_and_swap() {
    let mut grid = GridPolicy::new(GridSpec::preset("tiled", 3).unwrap(), &[1, 2]).unwrap();
    let slots = [Rect::new(0, 0, 10, 5); 3];
    let p = SlotPicker {
        slots: &slots,
        russian: false,
    };
    assert!(p.choose(&mut grid, 1, 'B'));
    assert_eq!(grid.windows, [Some(2), Some(1), None]);
    assert!(p.choose(&mut grid, 2, 'в'));
    assert_eq!(grid.windows, [None, Some(1), Some(2)]);
    assert!(!p.choose(&mut grid, 1, 'Z'));
}
#[test]
fn picker() {
    variants(picker_variant);
}
fn picker_variant(l: UiLang, t: UiTier) {
    let mut b = Compositor::new(t).compose(120, 36, &[], &[]);
    let windows = [
        Rect::new(0, 1, 80, 26),
        Rect::new(80, 1, 40, 18),
        Rect::new(80, 19, 40, 9),
        Rect::new(44, 22, 40, 13),
    ];
    let code = "use std::net::TcpListener;\n\npub fn main() -> Result<()> {\n    let cfg = Config::load(\"app.toml\")?;\n    let listener = TcpListener::bind(cfg.addr)?;\n    // accept loop, one task per client\n    for stream in listener.incoming() {\n        spawn(handle(stream?));\n    }\n    Ok(())\n}\n\nfn handle(s: TcpStream) -> Task {\n    Task::new(async move {\n        let req = read_request(&s).await?;\n        route(req).await\n    })\n}";
    let tests = "$ cargo test\n   Compiling app v0.4.0\n    Finished test profile in 6.12s\nrunning 124 tests\ntest api::login ... ok\ntest api::logout ... ok\ntest db::pool ... ok\ntest db::retry ... FAILED\ntest router::match ... ok\n\nfailures: db::retry\ntest result: FAILED. 123 passed; 1 failed";
    let logs = "14:32:01 GET  /health      200\n14:32:02 GET  /            200\n14:32:04 POST /            401\n14:32:04 POST /            200\n14:32:07 GET  /orders?p=2  200\n14:32:09 GET  /orders?p=3  200\n14:32:11 PUT  /orders/77   204";
    let notes = l.tr(
        "# Today\n- [x] Connection pool\n- [ ] db::retry fails\n- [ ] Benchmarks",
        "# Сегодня\n- [x] пул соединений\n- [ ] db::retry падает\n- [ ] бенчмарки",
    );
    for c in &mut b.content {
        if c.symbol() == " " {
            c.set_fg(TXT);
        }
    }
    let bar = Style::default().fg(TXT).bg(BAR);
    b.set_string(0, 0, " ".repeat(120), bar);
    for (x, label, fg, bold) in [
        (1, "≡", ACC, true),
        (3, l.tr("Ctrl+B — menu", "Ctrl+B — меню"), DIM, false),
        (38, "○ 1 editor", DIM, false),
        (51, "◉", ACC, false),
        (53, "2 tests", TXT, true),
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
        b.set_string(
            x,
            0,
            label,
            if bold {
                bar.fg(fg).add_modifier(Modifier::BOLD)
            } else {
                bar.fg(fg)
            },
        );
    }
    for (i, (title, badge, body)) in [
        ("◆ nvim ~/src/app/db.rs", None, code),
        ("▸ cargo test ~/src/app", Some("✕ 1"), tests),
        ("≡ tail -f logs/api.log", Some("●"), logs),
        ("✎ notes ~/notes/todo.md", None, notes),
    ]
    .into_iter()
    .enumerate()
    {
        let r = windows[i];
        let active = i == 1;
        for y in r.y..r.bottom() {
            b.set_string(
                r.x,
                y,
                " ".repeat(r.width as usize),
                Style::default().fg(TXT).bg(PANEL),
            );
        }
        WindowFrame {
            tier: t,
            active,
            title,
            lock_badge: badge,
        }
        .render_with_hits(r, &mut b);
        let style = Style::default().bg(PANEL);
        let dim = |c| {
            if active {
                c
            } else {
                // Two-stage fade avoids rounding both half channels upward.
                if c == TXT {
                    mix_color(mix_color(c, PANEL, 0.15), PANEL, 2.0 / 17.0)
                } else {
                    mix_color(c, PANEL, 0.25)
                }
            }
        };
        let path = title.rsplit_once(" ").unwrap().1;
        let offset = title.chars().count() - path.chars().count();
        if !active {
            b.set_style(Rect::new(r.x + 8, r.y, offset as u16, 1), style.fg(DIM));
        }
        for x in r.x..r.right() {
            for y in r.y..r.bottom() {
                let c = &mut b[(x, y)];
                if matches!(c.symbol(), "─" | "│" | "╭" | "╮" | "╰" | "╯") {
                    c.modifier.remove(Modifier::BOLD);
                }
            }
        }
        b.set_string(
            r.x + 8 + offset as u16,
            r.y,
            path,
            style
                .fg(if active { DIM } else { FAINT })
                .remove_modifier(Modifier::BOLD),
        );
        if let Some(text) = badge {
            b.set_string(
                r.right() - text.chars().count() as u16 - 3,
                r.y,
                format!(" {text} "),
                style
                    .fg(if active { RED } else { AMBER })
                    .add_modifier(Modifier::BOLD),
            );
        }
        for (dy, line) in body.lines().enumerate() {
            let y = r.y + 1 + dy as u16;
            let base = match i {
                0 if line.contains("//") => DIM,
                1 if line.starts_with("failures") => RED,
                3 if dy == 0 => ACC,
                3 if dy == 2 => AMBER,
                _ => TXT,
            };
            b.set_stringn(r.x + 2, y, line, r.width as usize - 4, style.fg(dim(base)));
            let tokens: &[(&str, _)] = match i {
                0 => &[
                    ("use ", PINK),
                    ("pub ", PINK),
                    ("fn ", PINK),
                    ("let ", PINK),
                    ("for ", PINK),
                    (" in", PINK),
                    ("async move", PINK),
                    ("main", BLUE),
                    ("handle", BLUE),
                    ("\"app.toml\"", GREEN),
                    ("TcpListener::", TEAL),
                    ("route", BLUE),
                    ("spawn", BLUE),
                    ("read_request", BLUE),
                    ("Task", TEAL),
                    ("Result", TEAL),
                    ("Config", TEAL),
                    ("TcpStream", TEAL),
                    ("Ok", TEAL),
                ],
                1 => &[
                    ("$ ", DIM),
                    ("Compiling", GREEN),
                    ("Finished", GREEN),
                    ("ok", GREEN),
                    ("FAILED", RED),
                ],
                2 => &[
                    (&line[..8], DIM),
                    ("GET", BLUE),
                    ("PUT", AMBER),
                    ("POST", AMBER),
                    ("200", GREEN),
                    ("204", GREEN),
                    ("401", RED),
                ],
                _ => &[],
            };
            for &(token, fg) in tokens {
                if token == "handle" && !line.starts_with("fn ") {
                    continue;
                }
                if let Some(at) = line.find(token) {
                    let token = token.trim_end_matches(':');
                    b.set_string(r.x + 2 + at as u16, y, token, style.fg(dim(fg)));
                }
            }
        }
    }
    // Destination slots are independent of the current window bounds.
    let slots = [
        Rect::new(0, 1, 42, 22),
        Rect::new(80, 1, 40, 17),
        Rect::new(80, 18, 40, 9),
        windows[3],
    ];
    let p = SlotPicker {
        slots: &slots,
        russian: l == UiLang::Ru,
    };
    let before = b.clone();
    p.overlay(&mut b, t);
    export("08-grid-slots", l, t, &b);
    for (pos, letter) in [
        ((21, 12), l.tr("A", "а")),
        ((100, 9), l.tr("B", "б")),
        ((100, 22), l.tr("C", "в")),
        ((64, 28), l.tr("D", "г")),
    ] {
        assert_eq!(b[pos].symbol(), letter);
    }
    assert_eq!(b[(82, 2)], before[(82, 2)]);
    if t == UiTier::T0 {
        return;
    }
    assert_eq!(b[(80, 1)].fg, ACC);
    assert_eq!(b[(0, 1)].fg, FAINT);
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
        if name == "08-grid-slots" {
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
