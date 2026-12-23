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
fn queries() {
    let mut t = Terminal::new(20, 5, 0);
    let q=b"\x1b[>0q\x1b[?u\x1b]7501;?\x1b\\\x1b[0c\x1b[?2026$p\x1b_Ga=q;AAA\x1b\\xx\x1b[6n\x1b]10;?\x1b\\\x1b]11;?\x1b\\";
    let got: Vec<_> = q.iter().flat_map(|b| t.feed(&[*b])).collect();
    assert_eq!(got,b"\x1bP>|vibe(1)\x1b\\\x1b[?0u\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth\x07\x1b[?1;2c\x1b[?2026;2$y\x1b[1;3R\x1b]10;rgb:ffff/ffff/ffff\x1b\\\x1b]11;rgb:0000/0000/0000\x1b\\");
    t.replay(q);
    assert!(t.feed(b"").is_empty())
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
