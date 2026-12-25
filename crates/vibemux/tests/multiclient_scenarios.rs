#![cfg(unix)]
#![deny(unsafe_code)]
mod multiclient_support;
use multiclient_support::{Client, Mux};
const DETACHED: &str = "[detached (from session demo)]";
fn body(s: &str) -> &str {
    s.trim_matches([' ', '·']).trim_matches('│').trim()
}
fn output(c: &Client, s: &str) -> Vec<String> {
    c.until(s, |l| l.iter().any(|r| body(r) == s))
}
#[test]
fn s01_to_03_broadcast_second_writer_and_interleaving() {
    let (_m, mut a, mut b) = Mux::pair();
    a.send("echo HELLO-A\r");
    for c in [&a, &b] {
        output(c, "HELLO-A");
    }
    b.send("echo HELLO-B\r");
    for c in [&a, &b] {
        output(c, "HELLO-B");
    }
    a.send("ec");
    b.until("partial command", |l| {
        l.iter().any(|r| r.trim_end().ends_with("ec"))
    });
    b.send("ho X");
    a.see("echo X");
    a.send("\r");
    for c in [&a, &b] {
        let rows = output(c, "X");
        assert_eq!(rows.iter().filter(|r| r.contains("echo X")).count(), 1);
        assert_eq!(rows.iter().filter(|r| body(r) == "X").count(), 1);
    }
}
#[test]
fn s04_to_06_and_08_windows_split_switch_close() {
    let (_m, mut a, mut b) = Mux::pair();
    a.send("echo FIRST\r");
    output(&b, "FIRST");
    a.prefix("c");
    for c in [&a, &b] {
        let l = c.see("◉ 2");
        assert!(l.join("\n").contains("○ 1"));
    }
    a.send("echo LEFT\r");
    output(&b, "LEFT");
    a.prefix("%");
    a.send("echo RIGHT\r");
    for c in [&a, &b] {
        c.until("side by side", |l| {
            l.iter().any(|r| r.contains("LEFT") && r.contains("RIGHT"))
        });
    }
    a.prefix("\x1b[C");
    for c in [&a, &b] {
        output(c, "FIRST");
        c.see("◉ 1");
    }
    a.prefix("&");
    for c in [&a, &b] {
        c.see("RIGHT");
        c.gone("○ 2");
        c.gone("FIRST");
    }
    b.send("echo SURVIVED\r");
    for c in [&a, &b] {
        c.see("SURVIVED");
    }
}
#[test]
fn s07_rename() {
    let (m, mut a, b) = Mux::pair();
    a.prefix(",\x15UI2");
    a.see("Rename window: UI2");
    b.gone("Rename window");
    a.capture("m1-rename-A");
    b.capture("m1-rename-B");
    a.send("\r");
    for c in [&a, &b] {
        c.see("1 UI2");
    }
    a.capture("m1-renamed-A");
    b.capture("m1-renamed-B");
    a.prefix(",\x15discard");
    a.see("Rename window: discard");
    a.send("\x1b");
    a.gone("Rename window");
    a.send("echo CHECK\r");
    for c in [&a, &b] {
        output(c, "CHECK");
        c.see("1 UI2");
    }
    let pane = m.run(&["capture-pane", "-p"]);
    assert!(!pane.contains("UI2") && !pane.contains("discard"));
}
#[test]
fn s09_sizes() {
    let (_m, mut a, mut b) = Mux::pair();
    a.prefix("r");
    b.see("120×36");
    a.send("printf '%094dEND\\n' 7\r");
    let owner = a.see("7END");
    let crop = b.see("7END");
    assert!(crop.join("").contains('▸') && crop.join("").contains('▾'));
    // The two clip markers replace cells on the last column and row.
    for (i, row) in crop[2..].iter().enumerate() {
        let mut expected = owner[i + 1].chars().take(100).collect::<Vec<_>>();
        if i == 14 {
            expected[99] = '▸';
        }
        if i == 27 {
            expected[50] = '▾';
        }
        assert_eq!(*row, expected.into_iter().collect::<String>());
    }
    a.capture("m2-sizes-owner-A");
    b.capture("m2-sizes-crop-B");
    b.prefix("rstty size\r");
    // Two rows are reserved for the bar and pane title. Send the command in the same write as the take.
    let small = output(&b, "28 100");
    assert!(small.iter().any(|r| r.contains("7END")));
    let big = output(&a, "28 100");
    assert!(big[0].contains("100×30"));
    for (i, row) in small[1..].iter().enumerate() {
        let line = &big[i + 4];
        assert_eq!(line.chars().skip(10).take(100).collect::<String>(), *row);
        assert!(
            line.chars()
                .take(10)
                .chain(line.chars().skip(110))
                .all(|ch| matches!(ch, ' ' | '·'))
        );
    }
    a.capture("m2-sizes-letterbox-A");
    b.capture("m2-sizes-owner-B");
}
#[test]
fn s10_local_overlays() {
    let (m, mut a, mut b) = Mux::pair();
    m.run(&["set-buffer", "-b", "shelf-only", "private"]);
    for (key, label, marker) in [
        ("\x1b[A", "All desktops", "OVERLIVE"),
        (" ", "Windows", "SEARCHLIVE"),
    ] {
        a.prefix(key);
        let rows = a.see(label);
        assert!(!rows.join(" ").contains("Clipboard:"));
        b.send(&format!("echo {marker}\r"));
        output(&b, marker);
        b.gone(label);
        a.see(label);
        if label == "All desktops" {
            a.see(marker);
        }
        a.send("\x1b");
        output(&a, marker);
    }
}
#[test]
fn s11_scroll() {
    let (m, mut a, mut b) = Mux::pair();
    b.prefix("r");
    a.see("100×30");
    m.run(&["copy-mode", "-t", "demo"]);
    // A session-targeted copy-mode may select the current size owner.
    // Release that display before using it as the live writer.
    b.see("[scroll +0/");
    m.run(&["copy-mode", "-q", "-t", "demo"]);
    b.gone("[scroll +");
    b.send("seq 1 70; echo READY\r");
    output(&a, "READY");
    a.prefix("[");
    a.see("[scroll +0/");
    a.send("\x1b[5~");
    let before = a.until("scrolled", |l| {
        l.iter().any(|r| r.contains("[scroll +")) && !l.iter().any(|r| r.contains("[scroll +0/"))
    });
    b.send("seq 101 150\r");
    output(&b, "150");
    let offset = |r: &str| {
        r.split_once("[scroll +")?
            .1
            .split_once("/")?
            .0
            .parse::<usize>()
            .ok()
    };
    let initial = before.iter().find_map(|r| offset(r)).unwrap();
    let after = a.until("history growth", |l| {
        l.iter()
            .any(|r| offset(r).is_some_and(|n| n >= initial + 50))
    });
    let numbers = |l: &[String]| {
        l.iter()
            .filter_map(|s| body(s).parse::<usize>().ok())
            .collect::<Vec<_>>()
    };
    assert!(numbers(&before).len() > 15);
    assert_eq!(
        numbers(&before),
        numbers(&after),
        "{}\n{}",
        before.join("\n"),
        after.join("\n")
    );
    a.send("q");
    output(&a, "150");
}
#[test]
fn s12_float_dock_restore() {
    let (_m, mut a, b) = Mux::pair();
    a.send("echo FLOATME\r");
    output(&b, "FLOATME");
    a.prefix("F");
    for c in [&a, &b] {
        c.see("◱ floating");
        c.see("FLOATME");
    }
    a.prefix("h");
    for c in [&a, &b] {
        c.gone("FLOATME");
        c.see("Minimized");
    }
    a.prefix("H");
    for c in [&a, &b] {
        c.see("FLOATME");
        c.see("◱ floating");
    }
}
#[test]
fn s13_grid() {
    let (_m, mut a, b) = Mux::pair();
    a.prefix("%");
    a.send("echo GRID\r");
    for c in [&a, &b] {
        let rows = c.see("GRID");
        assert!(rows.iter().any(|r| {
            r.split_once("GRID")
                .is_some_and(|(left, _)| (60..75).contains(&left.chars().count()))
        }));
    }
    a.prefix("G\x1b[C\r");
    for c in [&a, &b] {
        c.until("wide left", |l| {
            l.iter().any(|r| {
                r.split_once("GRID")
                    .is_some_and(|(left, _)| left.chars().count() >= 80)
            })
        });
    }
}
#[test]
fn s14_and_18_detach_rejoin() {
    let (m, mut a, mut b) = Mux::pair();
    a.prefix("d");
    a.exit(DETACHED);
    b.send("echo STILLHERE\r");
    output(&b, "STILLHERE");
    b.until("solo bar", |l| {
        l[0].contains("demo") && !l[0].contains("client")
    });
    b.prefix("c");
    b.prefix("%");
    b.send("echo REJOIN\r");
    b.see("REJOIN");
    let a = m.rejoin();
    a.see("◉ 2");
    a.until("right pane", |l| {
        l.iter().any(|r| r.find("REJOIN").is_some_and(|x| x > 45))
    });
}
#[test]
fn s15_view_only() {
    let (m, a, mut b) = Mux::pair();
    b.prefix("r");
    a.see("100×30");
    let mut c = m.viewer();
    c.see("100×30");
    c.gone("Ctrl+B r");
    c.prefix("r");
    c.send("echo BLOCKME\r");
    c.see("View only — input is off");
    b.send("echo VIEWOK\r");
    output(&c, "VIEWOK");
    output(&b, "VIEWOK");
    output(&a, "VIEWOK");
    a.see("100×30");
    c.gone("Ctrl+B r");
    c.see("View only — input is off");
    c.capture("m5-viewonly-C");
    b.capture("m5-owner-B");
    assert!(!m.run(&["capture-pane", "-p"]).contains("BLOCKME"));
}
#[test]
fn s16_detach_others() {
    let (m, a, mut b) = Mux::pair();
    let c = m.viewer();
    b.see("3 clients");
    let list = m.run(&["list-clients"]);
    let name = list
        .lines()
        .find(|r| r.contains("100x30"))
        .unwrap()
        .split(':')
        .next()
        .unwrap();
    m.run(&["detach-client", "-a", "-t", name]);
    a.exit(DETACHED);
    c.exit(DETACHED);
    b.send("echo KEPT\r");
    output(&b, "KEPT");
    assert_eq!(m.run(&["list-clients"]).lines().count(), 1);
}
#[test]
fn s17_kill_session() {
    let (m, a, b) = Mux::pair();
    m.run(&["kill-session", "-t", "demo"]);
    for c in [a, b] {
        c.exit("[session demo closed]");
    }
}
#[test]
fn s19_slim_bar() {
    let (m, a, mut b) = Mux::pair();
    b.prefix("r");
    let check = |n| {
        let s = format!("demo · {n} clients");
        let rows = a.see(&s);
        assert!(rows[0].contains("Size set by") && rows[1].contains(&s));
        a.amber();
        b.until(&s, |l| l[0].contains(&s));
    };
    a.see("100×30");
    check(2);
    a.capture("m8-slimbar-nonowner-A");
    b.capture("m8-slimbar-owner-B");
    let _c = m.viewer();
    check(3);
}

#[test]
fn launcher_and_settings_are_live() {
    let (m, mut a, _b) = Mux::pair();
    a.prefix("a");
    a.see("show all");
    a.send("\x14");
    a.see("terminal only");
    a.send("bash");
    a.see("/usr/bin/bash");
    a.send("\t");
    a.see("Actions");
    a.send("s");
    a.see("◉ 2");
    a.send("printf LIVE%s OK\r");
    a.see("LIVEOK");
    a.prefix("T");
    a.see("All settings");
    a.send("\x1b[B\x1b[B\x1b[B\r");
    a.send("a");
    a.gone("All settings");
    a.see("Settings");
    assert!(
        std::fs::read_to_string(m.settings_path())
            .unwrap()
            .contains("reduced_motion = true")
    );
    a.prefix("d");
    a.exit("[detached (from session demo)]");
}
#[test]
fn pointer_launch_and_float_snap() {
    let (_m, mut a, _b) = Mux::pair();
    let bar = a.see("demo");
    let x = bar[0]
        .chars()
        .enumerate()
        .filter(|(_, c)| *c == '+')
        .last()
        .unwrap()
        .0
        + 1;
    a.send(&format!("\x1b[<0;{x};1M\x1b[<0;{x};1m"));
    a.see("show all");
    a.prefix("F");
    a.see("Floating desktop");
    let lines = a.see("◱ floating");
    let row = lines.iter().position(|s| s.contains("◱ floating")).unwrap();
    let x = lines[row]
        .chars()
        .position(|c| c == '╭' || c == '┏')
        .unwrap()
        + 10;
    let y = row + 1;
    a.send(&format!("\x1b[<0;{x};{y}M\x1b[<32;120;{y}M"));
    a.see("Right half");
    a.see("60×18");
    a.send(&format!("\x1b[<0;120;{y}m"));
    a.gone("Right half");
}

fn green(a: &mut Client, index: usize) {
    a.prefix(">");
    a.see("To desktop");
    a.send(&format!("{}\r", "\x1b[B".repeat(index)));
    a.gone("To desktop");
}
#[test]
fn green_size_lock_and_placement() {
    let (m, mut a, _b) = Mux::pair();
    let flag = || m.run(&["display-message", "-p", "#{vibemux_pane_fixed_size}"]);
    assert_eq!(flag().trim(), "0");
    green(&mut a, 13);
    a.see("Fixed size");
    assert_eq!(flag().trim(), "1");
    green(&mut a, 13);
    a.gone("Fixed size");
    assert_eq!(flag().trim(), "0");
    a.prefix("%");
    a.send("echo POSITIONED\r");
    a.see("POSITIONED");
    for (index, x, y) in [
        (4, 0, 1),
        (5, 60, 1),
        (6, 0, 18),
        (7, 60, 18),
        (0, 0, 1),
        (1, 61, 1),
        (2, 0, 1),
        (3, 0, 19),
        (8, 0, 1),
    ] {
        green(&mut a, index);
        a.until("tiled content at placement origin", |rows| {
            !rows.iter().any(|row| row.contains("◱ floating"))
                && rows[y].chars().nth(x) == Some('╭')
                && rows[y + 1]
                    .chars()
                    .skip(x)
                    .take(60)
                    .collect::<String>()
                    .contains("POSITIONED")
        });
    }
}
#[test]
fn green_move_desktop_breaks_then_joins() {
    let (_m, mut a, b) = Mux::pair();
    a.prefix("%");
    a.send("echo MOVED\r");
    b.see("MOVED");
    let choose = |a: &mut Client, direction: &str| {
        a.prefix(">");
        a.see("To desktop");
        a.send(&format!("{}\r", "\x1b[B".repeat(15)));
        a.see("New desktop");
        a.send(&format!("{direction}\r"));
        a.gone("To desktop");
    };
    choose(&mut a, "\x1b[B");
    b.see("◉ 2");
    choose(&mut a, "\x1b[A");
    b.gone("○ 1");
    b.see("MOVED");
}
#[test]
fn ribbon_pin_click_reserves_three_rows_below_slim_bar() {
    let (_m, mut a, _b) = Mux::pair();
    for (row, top) in [(7, 4), (8, 1)] {
        a.prefix("");
        a.see("Pin ribbon");
        a.send(&format!("\x1b[<0;106;{row}M\x1b[<0;106;{row}m\x1b"));
        a.gone("Pin ribbon");
        a.until("pane below reserved rows", |rows| {
            rows[0].contains("Ctrl+B") && rows[top].contains('●')
        });
    }
}
