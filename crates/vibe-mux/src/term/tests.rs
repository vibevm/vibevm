#![deny(unsafe_code)]
use super::*;
#[test]
fn reflow() {
    let mut t = Terminal::new(8, 2, 5000);
    t.feed("\x1b]8;;https://example.org\x07\x1b[38;2;2;3;4mabcd界🙂ef".as_bytes());
    for width in [8, 5, 8] {
        t.resize(width, 2, false);
        let g = t.grid();
        assert_eq!(g.clean_copy(), "abcd界🙂ef");
        let cells = g.history.iter().chain(&g.rows).flat_map(|r| &r.cells);
        for c in cells {
            assert_eq!(c.link.as_deref(), Some("https://example.org"));
            assert_eq!(c.style.fg, Color::Rgb(2, 3, 4))
        }
    }
}
#[test]
fn reflow_corpus_preserves_marks_images_vs16_and_conpty_history() {
    use ShellMark::*;
    let mut t = Terminal::new(120, 4, 100);
    t.feed(b"abc\x1b]133;A;cl=m\x07\x1b[1m\x1b7\x1b[0m");
    t.feed(&[b'x'; 116]);
    t.feed("❤\u{fe0f}界🙂\x1b]133;B;aid=123\x07".as_bytes());
    assert_eq!(t.grid().rows[0].cells.len(), 119);
    assert_eq!(t.grid().rows[1].cells[0].text, "❤\u{fe0f}");
    t.state.grid.rows[1].image = Some((7, 6));
    t.feed(&[b'y'; 114]);
    t.feed(b"\x1b]133;D;42;aid=123\x07");
    assert_eq!(
        t.events().collect::<Vec<_>>(),
        [
            Event::ShellMark(Prompt),
            Event::ShellMark(Input),
            Event::ShellMark(Finish(Some(42)))
        ]
    );
    assert_eq!(osc133::parse("A;aid=123"), Some(Prompt));
    assert_eq!(osc133::parse("D;0;aid=123"), Some(Finish(Some(0))));
    assert_eq!(osc133::parse("D;bad;aid=123"), None);
    let before = t.grid().clone();
    for width in [40, 80, 25, 60, 160, 30, 90, 45, 70, 120] {
        t.resize(width, 4, false);
        let g = t.grid();
        assert_eq!(g.clean_copy(), before.clean_copy());
        assert_eq!(g.x, g.rows[g.y].cells.len());
        let rows = g.history.iter().chain(&g.rows);
        assert_eq!(rows.clone().flat_map(|r| &r.marks).count(), 3);
        let mut offset = 0;
        let mut anchors = Vec::new();
        let mut images = Vec::new();
        for row in rows {
            anchors.extend(row.marks.iter().map(|m| (offset + m.col, m.mark)));
            if let Some((id, x)) = row.image {
                images.push((id, offset + usize::from(x)));
            }
            offset += row.cells.len();
        }
        assert_eq!(
            anchors,
            [(3, Prompt), (125, Input), (239, Finish(Some(42)))]
        );
        assert_eq!(images, [(7, 125)]);
    }
    let g = t.grid();
    assert_eq!((g.x, g.y), (120, 1));
    assert_eq!(g.saved, before.saved);
    assert_eq!(
        g.rows[0].marks,
        [RowMark {
            col: 3,
            mark: Prompt
        }]
    );
    assert_eq!(
        g.rows[1].marks,
        [
            RowMark {
                col: 6,
                mark: Input
            },
            RowMark {
                col: 120,
                mark: Finish(Some(42))
            }
        ]
    );
    assert_eq!(g.rows[1].image, Some((7, 6)));
    t.feed(b"!\x1b8");
    assert_eq!(t.grid().rows[2].cells[0].text, "!");
    assert_eq!((t.grid().x, t.grid().y), (3, 0));
    assert!(t.grid().style.bold);

    let mut t = Terminal::new(10, 2, 100);
    t.feed(b"abcdefghijklmnop\r\nlive\r\nend");
    for (width, count) in [(4, 4), (10, 2)] {
        t.resize(width, 2, true);
        assert_eq!(t.grid().history.len(), count);
        assert_eq!(t.grid().clean_copy(), "abcdefghijklmnop\nlive\nend");
        assert_eq!(t.grid().screen_copy(false), "live\nend");
    }
    let mut t = Terminal::new(80, 2, 100);
    t.feed(b"a\x1b[75G");
    for width in [5, 80] {
        t.resize(width, 2, false);
        assert!(t.grid().history.is_empty());
        assert_eq!(t.grid().rows[0].cells.len(), 1);
        assert!(!t.grid().rows[0].wrapped);
    }
}

#[test]
fn pixel_size_csi_t_and_dcs_passthrough() {
    let mut t = Terminal::new(80, 24, 0);
    let queries = b"\x1b[14t\x1b[16t\x1b[18t";
    t.feed(b"live");
    let size = TermSize {
        xpixel: 640,
        ypixel: 384,
        ..TermSize::cells(80, 24)
    };
    t.resize_size(size, false);
    assert_eq!(t.feed(queries), b"\x1b[4;384;640t\x1b[6;16;8t\x1b[8;24;80t");
    t.resize_size(
        TermSize {
            xpixel: 800,
            ypixel: 480,
            ..size
        },
        true,
    );
    assert_eq!(
        t.feed(queries),
        b"\x1b[4;480;800t\x1b[6;20;10t\x1b[8;24;80t"
    );
    assert_eq!(t.grid().clean_copy(), "live");
    t.resize(40, 12, false);
    assert_eq!(t.feed(queries), b"\x1b[4;0;0t\x1b[6;0;0t\x1b[8;12;40t");

    use AllowPassthrough::*;
    for allow_passthrough in [Off, On, All] {
        let mut t = Terminal::configured(
            80,
            24,
            0,
            TerminalConfig {
                allow_passthrough,
                ..Default::default()
            },
        );
        let clipboard = b"\x1bPtmux;\x1b\x1b]52;c;aGVsbG8=\x07\x1b\\";
        t.replay(clipboard);
        assert_eq!(t.events().count(), 0);
        for byte in clipboard {
            t.feed(std::slice::from_ref(byte));
        }
        t.feed(b"a\x1bPtmux;\x1b\x1b[5 q\x1b\x1b]2;wrapped\x1b\x1b\\\x1b\\b");
        assert_eq!(t.grid().clean_copy(), "ab");
        if allow_passthrough == Off {
            assert_eq!(t.modes().cursor_shape, 0);
            assert_eq!(t.title(), "");
            assert_eq!(t.events().count(), 0);
        } else {
            assert_eq!(t.modes().cursor_shape, 5);
            assert_eq!(t.title(), "wrapped");
            assert_eq!(
                t.events().collect::<Vec<_>>(),
                [Event::Osc52(Osc52Write {
                    selections: "c".into(),
                    text: "hello".into()
                })]
            );
        }
    }
}

#[test]
fn modes() {
    let mut t = Terminal::new(10, 4, 0);
    assert_eq!(
        t.feed(b"\x1b[>3u\x1b[?1049h\x1b[?u\x1b[>1u\x1b[?1049l\x1b[?u\x1b[<u\x1b[?u"),
        b"\x1b[?0u\x1b[?3u\x1b[?0u"
    );
    t.feed(b"\x1b[?2026h\x1b[?2004h");
    assert!(t.synchronized(Instant::now()));
    assert!(!t.synchronized(Instant::now() + Duration::from_millis(151)));
    assert_eq!(t.paste("a\r\n\x1bb").concat(), b"\x1b[200~a\rb\x1b[201~");
    t.feed(b"\x1b[?9001h");
    assert_eq!(
        t.key(input::Key {
            ch: 'a',
            vk: 65,
            shift: true,
            ctrl: true,
            repeat: 2,
            ..Default::default()
        }),
        "\x1b[65;0;97;1;24;2_"
    )
}
#[test]
fn diff() {
    let mut t = Terminal::new(2, 1, 0);
    t.feed(b"ab");
    let mut d = pace::Diff::default();
    let mut b = vec![];
    for s in [b"".as_slice(), b"\rxy"] {
        t.feed(s);
        d.flush(
            t.grid(),
            if s.is_empty() { 1 } else { 20 },
            &mut b,
            |_, _, c| c.text.as_bytes().to_vec(),
        )
        .unwrap();
    }
    assert_eq!(b, b"axy");
    let mut p = pace::Pacer::default();
    let now = Instant::now();
    assert_eq!(p.tick(now, 3, 0), [(0, 2400), (1, 900)]);
    assert!(p.tick(now, 3, 0).is_empty());
    assert_eq!(p.tick(now + Duration::from_millis(33), 3, 0)[1], (2, 900))
}

#[test]
fn theme_switch() {
    let mut t = Terminal::new(4, 2, 0);
    let q = b"\x1b]10;?\x07\x1b]11;?\x07";
    t.set_light_theme(true);
    assert_eq!(
        t.feed(q),
        b"\x1b]10;rgb:1818/2020/2828\x07\x1b]11;rgb:fafa/fafa/fafa\x07"
    );
    t.set_light_theme(false);
    assert_eq!(
        t.feed(q),
        b"\x1b]10;rgb:dddd/eeee/ffff\x07\x1b]11;rgb:1010/1818/2020\x07"
    );
}
#[test]
fn notifications_are_bounded_and_not_replayed() {
    let mut t = Terminal::new(4, 2, 0);
    t.replay(b"\x1b]9;old\x07");
    t.feed(b"\x1b]9;hello\x07\x1b]777;notify;title;one;two\x1b\\\x1b]99;i=1;done\x07");
    let notes = t.take_notifications();
    assert_eq!(
        notes
            .iter()
            .map(|n| (n.protocol, n.title.as_str(), n.body.as_str()))
            .collect::<Vec<_>>(),
        [
            (9, "", "hello"),
            (777, "title", "one;two"),
            (99, "", "done")
        ]
    );
    t.feed(format!("\x1b]9;a\u{85}\u{202e}{}\x07", "界".repeat(300)).as_bytes());
    assert_eq!(
        t.take_notifications()[0].body,
        format!("a{}", "界".repeat(170))
    );
    for i in 0..65 {
        t.feed(format!("\x1b]9;{i}\x07").as_bytes());
    }
    let notes = t.take_notifications();
    assert_eq!(notes.len(), 64);
    assert_eq!(notes[0].body, "1");
}

#[test]
fn extension_and_flags() {
    struct Echo;
    impl OscExtension for Echo {
        fn handle(&mut self, code: u16, body: &str, bell: bool) -> OscAction {
            assert!(bell);
            OscAction::ReplyAndEvent(
                vec![255],
                Event::CustomOsc {
                    code,
                    body: body.into(),
                },
            )
        }
    }
    let mut t = Terminal::configured(
        20,
        5,
        0,
        TerminalConfig {
            extension: Some(Box::new(Echo)),
            xtversion: "demo".into(),
            ..Default::default()
        },
    );
    assert_eq!(t.feed(b"\x1b]900;abc\x07"), [255]);
    assert_eq!(
        t.events().next(),
        Some(Event::CustomOsc {
            code: 900,
            body: "abc".into()
        })
    );
    assert_eq!(
        t.feed(b"\x1b[=3u\x1b[>1u\x1b[=6;2u\x1b[?u\x1b[=2;3u\x1b[?u\x1b[<u\x1b[?u"),
        b"\x1b[?7u\x1b[?5u\x1b[?3u"
    );
}

#[test]
fn typed_live_only() {
    let mut t = Terminal::new(20, 5, 0);
    let stream = b"\x1b]52;c;?\x07\x1b]52;;SGVs\nbG8=\x07\x1b]133;D;4\x07";
    t.replay(stream);
    assert_eq!(t.events().count(), 0);
    assert!(t.feed(stream).is_empty());
    assert_eq!(
        t.events().collect::<Vec<_>>(),
        [
            Event::Osc52(Osc52Write {
                selections: "c".into(),
                text: "Hello".into()
            }),
            Event::ShellMark(ShellMark::Finish(Some(4)))
        ]
    );
    assert_eq!(
        t.paste_forced("a\t\n\x01\u{9b}\u{202e}\x1b[201~", true)
            .concat(),
        "\x1b[200~a\t\n␛[201~\x1b[201~".as_bytes()
    );
}

#[test]
fn conpty_keeps_physical_rows_and_history() {
    let mut t = Terminal::new(4, 2, 20);
    t.feed("old\r\nab界cde".as_bytes());
    assert!(t.grid().rows[0].wrapped);
    t.resize(3, 3, true);
    let g = t.grid();
    assert_eq!(g.history.len(), 1);
    assert_eq!((g.x, g.y), (2, 1));
    assert_eq!(g.rows[0].cells.len(), 2);
    assert_eq!(g.rows[1].cells[0].text, "c");
    assert!(!g.rows[0].wrapped);
    t.resize(9, 4, true);
    assert_eq!(t.grid().history.len(), 1);
    assert_eq!(t.grid().rows[1].cells[0].text, "c");
}
#[test]
fn win32_paste_overrides_bracketed_mode() {
    let mut t = Terminal::new(10, 4, 0);
    t.feed(b"\x1b[?2004h\x1b[?9001h");
    assert_eq!(t.paste("a\nb").concat(), b"a\x1b\rb");
}

#[test]
fn large_osc52_payload_streams_through_terminal_parser() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut t = Terminal::new(80, 24, 0);
    let payload = "Карман-payload\n".repeat(5000);
    assert!(payload.len() > 65_536);
    let seq = format!("\x1b]52;c;{}\x07", STANDARD.encode(&payload));
    assert!(t.feed(seq.as_bytes()).is_empty());
    assert_eq!(
        t.events().collect::<Vec<_>>(),
        [Event::Osc52(Osc52Write {
            selections: "c".into(),
            text: payload,
        })]
    );
}
