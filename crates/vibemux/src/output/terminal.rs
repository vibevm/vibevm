#![deny(unsafe_code)]
use super::relay::{Link, Request};
use crate::compositor::encode_frame;
use crate::input::{KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers as M};
use crate::shell::workflows::sessions::{connection_lost, connection_message};
use ratatui_core::layout::Rect;
use ratatui_crossterm::crossterm::{
    cursor::{Hide, Show},
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, MouseEventKind},
    execute,
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::{
    env,
    io::{self, IsTerminal, Read, Write},
    time::Duration,
};
use vibe_tui_kit::{UiLang, UiTier};
struct Raw(bool);
impl Raw {
    fn enter() -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        let enhanced = terminal::supports_keyboard_enhancement().unwrap_or(false)
            && execute!(
                io::stdout(),
                event::PushKeyboardEnhancementFlags(
                    event::KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES
                )
            )
            .is_ok();
        let guard = Self(enhanced);
        execute!(
            io::stdout(),
            EnterAlternateScreen,
            EnableMouseCapture,
            event::EnableFocusChange,
            Hide
        )?;
        Ok(guard)
    }
}
impl Drop for Raw {
    fn drop(&mut self) {
        let _ = execute!(
            io::stdout(),
            event::DisableFocusChange,
            DisableMouseCapture,
            Show,
            LeaveAlternateScreen
        );
        if self.0 {
            let _ = execute!(io::stdout(), event::PopKeyboardEnhancementFlags);
        }
        let _ = terminal::disable_raw_mode();
    }
}
fn size((w, h): (u16, u16)) -> [u16; 4] {
    // Crossterm's Unix backend reads TIOCGWINSZ (whole viewport pixels).
    let (x, y) = terminal::window_size()
        .ok()
        .filter(|s| s.columns > 0 && s.rows > 0)
        .map(|s| (s.width / s.columns, s.height / s.rows))
        .unwrap_or_default();
    [w, h, w.saturating_mul(x), h.saturating_mul(y)]
}
// Probe before crossterm starts parsing input: CSI 6;height;width t is
// otherwise indistinguishable from user input to the event reader.
#[cfg(unix)]
fn probe(size: &mut [u16; 4]) -> Vec<u8> {
    use std::process::Command;
    if size[2] != 0 && size[3] != 0 {
        return vec![];
    }
    let mode = |min: &str, time: &str| {
        Command::new("stty")
            .args(["min", min, "time", time])
            .status()
            .is_ok_and(|s| s.success())
    };
    if !mode("0", "1") {
        return vec![];
    }
    let mut pending = Vec::new();
    if io::stdout()
        .write_all(b"\x1b[16t")
        .and_then(|_| io::stdout().flush())
        .is_ok()
    {
        let mut buf = [0; 64];
        while pending.len() < 64 {
            let Ok(n) = io::stdin().read(&mut buf) else {
                break;
            };
            if n == 0 {
                break;
            }
            pending.extend_from_slice(&buf[..n]);
            if let Some(start) = pending.windows(4).position(|w| w == b"\x1b[6;")
                && let Some(len) = pending[start..].iter().position(|&b| b == b't')
            {
                if let Ok(text) = std::str::from_utf8(&pending[start + 4..start + len])
                    && let Some((h, w)) = text.split_once(';')
                    && let (Ok(h), Ok(w)) = (h.parse::<u16>(), w.parse::<u16>())
                {
                    size[2] = size[0].saturating_mul(w);
                    size[3] = size[1].saturating_mul(h);
                    pending.drain(start..=start + len);
                }
                break;
            }
        }
    }
    mode("1", "0");
    pending
}
#[cfg(windows)]
fn probe(size: &mut [u16; 4]) -> Vec<u8> {
    // Query the attached console in a helper so the Rust driver needs no FFI.
    let script = r#"Add-Type -Name Font -Namespace ConsoleProbe -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("kernel32.dll")] public static extern System.IntPtr GetStdHandle(int n);
[System.Runtime.InteropServices.DllImport("kernel32.dll")] public static extern bool GetCurrentConsoleFont(System.IntPtr h,bool max,out long font);
[System.Runtime.InteropServices.DllImport("kernel32.dll")] public static extern uint GetConsoleFontSize(System.IntPtr h,uint index);
'@
$h=[ConsoleProbe.Font]::GetStdHandle(-12); $f=0L
if([ConsoleProbe.Font]::GetCurrentConsoleFont($h,$false,[ref]$f)){[ConsoleProbe.Font]::GetConsoleFontSize($h,($f -band 65535))}"#;
    if let Ok(o) = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .stderr(std::process::Stdio::inherit())
        .output()
        && let Ok(n) = String::from_utf8_lossy(&o.stdout).trim().parse::<u32>()
    {
        size[2] = size[0].saturating_mul(n as u16);
        size[3] = size[1].saturating_mul((n >> 16) as u16);
    }
    vec![]
}
fn bytes(k: KeyEvent) -> Vec<u8> {
    let mut b = match k.code {
        K::Char(c) if k.modifiers.contains(M::CONTROL) && c.is_ascii() => vec![c as u8 & 31],
        K::Char(c) => c.to_string().into_bytes(),
        K::F(n) => format!(
            "\x1b[{}~",
            [0, 11, 12, 13, 14, 15, 17, 18, 19, 20, 21, 23, 24]
                .get(n as usize)
                .unwrap_or(&0)
        )
        .into_bytes(),
        other => match other {
            K::Tab if k.modifiers.contains(M::SHIFT) => "\x1b[Z",
            K::Tab => "\t",
            K::BackTab => "\x1b[Z",
            K::Esc => "\x1b",
            K::Backspace => "\x7f",
            K::Enter => "\r",
            K::Up if k.modifiers.contains(M::SHIFT) => "\x1b[1;2A",
            K::Up => "\x1b[A",
            K::Down if k.modifiers.contains(M::SHIFT) => "\x1b[1;2B",
            K::Down => "\x1b[B",
            K::Left if k.modifiers.contains(M::SHIFT) => "\x1b[1;2D",
            K::Left => "\x1b[D",
            K::Right if k.modifiers.contains(M::SHIFT) => "\x1b[1;2C",
            K::Right => "\x1b[C",
            K::Home => "\x1b[H",
            K::End => "\x1b[F",
            K::Delete => "\x1b[3~",
            K::PageUp => "\x1b[5~",
            K::PageDown => "\x1b[6~",
            _ => "",
        }
        .as_bytes()
        .to_vec(),
    };
    if k.modifiers.contains(M::ALT) {
        b.insert(0, 27)
    }
    b
}
pub(crate) fn decode(b: &[u8]) -> KeyEvent {
    let code = match b {
        b"\t" => K::Tab,
        b"\r" => K::Enter,
        b"\x7f" => K::Backspace,
        b"\x1b" => K::Esc,
        b"\x1b[A" => K::Up,
        b"\x1b[1;2A" => return KeyEvent::new(K::Up, M::SHIFT),
        b"\x1b[B" => K::Down,
        b"\x1b[1;2B" => return KeyEvent::new(K::Down, M::SHIFT),
        b"\x1b[D" => K::Left,
        b"\x1b[1;2D" => return KeyEvent::new(K::Left, M::SHIFT),
        b"\x1b[C" => K::Right,
        b"\x1b[1;2C" => return KeyEvent::new(K::Right, M::SHIFT),
        b"\x1b[Z" => K::BackTab,
        b"\x1b[H" => K::Home,
        b"\x1b[F" => K::End,
        b"\x1b[24~" => K::F(12),
        b"\x1b[3~" => K::Delete,
        b"\x1b[5~" => K::PageUp,
        b"\x1b[6~" => K::PageDown,
        b"\x1b[<64M" => return KeyEvent::new(K::Up, M::ALT),
        b"\x1b[<65M" => return KeyEvent::new(K::Down, M::ALT),
        [v @ 1..=26] => return KeyEvent::new(K::Char((v + 96) as char), M::CONTROL),
        _ => std::str::from_utf8(b)
            .ok()
            .and_then(|s| s.chars().next())
            .map_or(K::Null, K::Char),
    };
    KeyEvent::new(code, M::NONE)
}
// The startup probe and piped input carry bytes, not decoded key events.
// Keep each UTF-8 character and buffered navigation sequence in a single tick.
pub(super) fn pointer(bytes: &[u8]) -> Option<(u8, u16, u16)> {
    let mut fields = std::str::from_utf8(bytes)
        .ok()?
        .strip_prefix("\x1b[<")?
        .strip_suffix('M')?
        .split(';');
    Some((
        fields.next()?.parse().ok()?,
        fields.next()?.parse().ok()?,
        fields.next()?.parse().ok()?,
    ))
}
fn buffered_key(input: &mut impl io::BufRead) -> io::Result<Vec<u8>> {
    let mut first = [0];
    if input.read(&mut first)? == 0 {
        return Ok(Vec::new());
    }
    let mut key = first.to_vec();
    let more = match first[0] {
        0xc2..=0xdf => 1,
        0xe0..=0xef => 2,
        0xf0..=0xf4 => 3,
        27 => match input.fill_buf()? {
            [b'[', b'A'..=b'D' | b'H' | b'F' | b'I' | b'O', ..] => 2,
            [b'[', b'1', b';', b'2', b'A'..=b'D', ..] => 5,
            [b'[', b'3' | b'5' | b'6', b'~', ..] => 3,
            _ => 0,
        },
        _ => 0,
    };
    if more > 0 {
        input.take(more).read_to_end(&mut key)?;
    }
    Ok(key)
}
fn detect_ssh_host() -> Option<String> {
    ssh_host(
        |key| env::var(key).ok(),
        || std::fs::read_to_string("/etc/hostname").ok(),
    )
}
fn ssh_host(
    get: impl Fn(&str) -> Option<String>,
    fallback: impl FnOnce() -> Option<String>,
) -> Option<String> {
    if !["SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY"]
        .into_iter()
        .any(|key| get(key).is_some_and(|s| !s.is_empty()))
    {
        return None;
    }
    ["HOSTNAME", "COMPUTERNAME"]
        .into_iter()
        .filter_map(get)
        .chain(std::iter::once_with(fallback).flatten())
        .map(|s| s.trim().to_owned())
        .find(|s| {
            !s.is_empty()
                && !s.starts_with('-')
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        })
}
pub(super) fn drive(mut link: Link, opening: &str, fresh: bool) -> io::Result<()> {
    let tty = io::stdin().is_terminal() && io::stdout().is_terminal();
    let guard = tty.then(Raw::enter).transpose()?;
    let russian = env::var("LC_ALL")
        .or_else(|_| env::var("LANG"))
        .is_ok_and(|s| s.starts_with("ru"));
    let color = env::var_os("NO_COLOR").is_none()
        && (env::var("COLORTERM").is_ok_and(|s| matches!(s.as_str(), "truecolor" | "24bit"))
            || env::var_os("WT_SESSION").is_some());
    let mut initial = size(terminal::size().unwrap_or((100, 30)));
    let pending = if tty { probe(&mut initial) } else { vec![] };
    let mut pending = pending.as_slice();
    let mut response = link.ask(Request::Display {
        opening: opening.into(),
        size: initial,
        color,
        russian,
        fresh,
    })?;
    // Idle pipes must still receive remote detach and session-end frames.
    let pipe = (!tty).then(|| {
        let (tx, rx) = std::sync::mpsc::sync_channel(16);
        std::thread::spawn(move || {
            let mut input = io::stdin().lock();
            loop {
                let key = buffered_key(&mut input);
                let eof = !key.as_ref().is_ok_and(|k| !k.is_empty());
                if tx.send(key).is_err() || eof {
                    break;
                }
            }
        });
        rx
    });
    loop {
        io::stdout().write_all(response.text.as_bytes())?;
        io::stdout().flush()?;
        if response.detached {
            break;
        }
        let mut key = vec![];
        let mut resize = None;
        if !pending.is_empty() {
            key = buffered_key(&mut pending)?;
        } else if let Some(rx) = &pipe {
            use std::sync::mpsc::RecvTimeoutError;
            match rx.recv_timeout(Duration::from_millis(40)) {
                Ok(result) => {
                    key = result?;
                    if key.is_empty() {
                        return Ok(());
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
                Err(RecvTimeoutError::Timeout) => (),
            }
        } else if event::poll(Duration::from_millis(40))? {
            match event::read()? {
                Event::Resize(w, h) => resize = Some(size((w, h))),
                Event::Key(k) if k.kind != KeyEventKind::Release => {
                    key = if guard.as_ref().is_some_and(|g| g.0)
                        && k.modifiers == M::SUPER | M::SHIFT
                        && matches!(k.code, K::Left | K::Right)
                    {
                        if k.code == K::Left {
                            b"\x1b[1;10D".to_vec()
                        } else {
                            b"\x1b[1;10C".to_vec()
                        }
                    } else {
                        bytes(k)
                    }
                }
                Event::FocusGained => key = b"\x1b[I".to_vec(),
                Event::FocusLost => key = b"\x1b[O".to_vec(),
                Event::Mouse(mouse) => match mouse.kind {
                    MouseEventKind::Down(button)
                    | MouseEventKind::Drag(button)
                    | MouseEventKind::Up(button)
                        if button == event::MouseButton::Left =>
                    {
                        let kind = match mouse.kind {
                            MouseEventKind::Down(_) => 0,
                            MouseEventKind::Drag(_) => 1,
                            _ => 2,
                        };
                        key = format!("\x1b[<{kind};{};{}M", mouse.column, mouse.row).into_bytes();
                    }
                    MouseEventKind::Moved => {
                        key = format!("\x1b[<35;{};{}M", mouse.column, mouse.row).into_bytes()
                    }
                    MouseEventKind::ScrollUp => key = b"\x1b[<64M".to_vec(),
                    MouseEventKind::ScrollDown => key = b"\x1b[<65M".to_vec(),
                    _ => (),
                },
                _ => continue,
            }
        }
        if let Some(size) = resize {
            initial = size;
        }
        response = match link.ask(Request::Tick { key, resize }) {
            Ok(frame) => frame,
            Err(err) if disconnected(err.kind()) => {
                let lang = if russian { UiLang::Ru } else { UiLang::En };
                let tier = if color { UiTier::T3 } else { UiTier::T0 };
                let clock = local_clock();
                let mut banner =
                    connection_lost(Rect::new(0, 0, initial[0], initial[1]), tier, lang, &clock);
                banner.cells.area = banner.rect;
                io::stdout().write_all(&encode_frame(None, &banner.cells, tier))?;
                io::stdout().flush()?;
                // Never replay an input whose acknowledgement was lost.
                let Some(frame) = [150, 350, 750].into_iter().find_map(|delay| {
                    std::thread::sleep(Duration::from_millis(delay));
                    link.reconnect(&response, initial, color, russian).ok()
                }) else {
                    drop(guard);
                    println!("{}", connection_message(lang, &clock));
                    return Ok(());
                };
                frame
            }
            Err(err) => return Err(err),
        };
    }
    drop(guard);
    let name = response.name.replace(char::is_control, " ");
    if tty && !response.closed {
        use vibe_tui_kit::UiLang;
        println!(
            "{}",
            crate::shell::workflows::sessions::Detached {
                lang: if russian { UiLang::Ru } else { UiLang::En },
                name: &name,
                desktops: response.counts.0,
                windows: response.counts.1,
                ssh_host: detect_ssh_host().as_deref()
            }
        );
    }
    match (russian, response.closed) {
        (true, true) => println!("[сессия {name} закрыта]"),
        (false, true) => println!("[session {name} closed]"),
        (true, false) => println!("[отключено от сессии {name}]"),
        (false, false) => println!("[detached (from session {name})]"),
    }
    Ok(())
}

#[test]
fn ssh_requires_a_session_and_uses_the_server_name() {
    assert_eq!(ssh_host(|_| Some(String::new()), || panic!()), None);
    for flag in ["SSH_CLIENT", "SSH_TTY", "SSH_CONNECTION"] {
        let get = |key: &str| (key == flag || key == "COMPUTERNAME").then(|| "server".into());
        assert_eq!(ssh_host(get, || panic!()).as_deref(), Some("server"));
    }
    assert_eq!(
        ssh_host(
            |key| (key == "SSH_CLIENT").then(|| "client".into()),
            || Some("remote\n".into())
        )
        .as_deref(),
        Some("remote")
    );
}

fn disconnected(kind: io::ErrorKind) -> bool {
    use io::ErrorKind::*;
    matches!(
        kind,
        UnexpectedEof | ConnectionReset | ConnectionAborted | BrokenPipe | NotConnected | TimedOut
    )
}
fn local_clock() -> String {
    #[cfg(unix)]
    let output = std::process::Command::new("/bin/date")
        .arg("+%H:%M")
        .output();
    #[cfg(windows)]
    let output = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-Command", "Get-Date -Format HH:mm"])
        .output();
    output
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|s| s.len() == 5 && s.as_bytes()[2] == b':')
        .unwrap_or_else(|| "--:--".into())
}
#[test]
fn lost_transport_only() {
    assert!(disconnected(io::ErrorKind::UnexpectedEof));
    assert!(!disconnected(io::ErrorKind::Other));
    assert_eq!(
        connection_message(UiLang::En, "14:02"),
        "Connection lost at 14:02 · reconnecting…"
    );
    assert_eq!(
        connection_message(UiLang::Ru, "14:02"),
        "Связь потеряна в 14:02 · переподключение…"
    );
}

#[test]
fn shifted_arrows_round_trip() {
    for (code, suffix) in [
        (K::Up, 'A'),
        (K::Down, 'B'),
        (K::Right, 'C'),
        (K::Left, 'D'),
    ] {
        let event = KeyEvent::new(code, M::SHIFT);
        let mut wire = bytes(event);
        assert_eq!(wire, format!("\x1b[1;2{suffix}").as_bytes());
        wire.push(b'x');
        let mut input = wire.as_slice();
        assert_eq!(decode(&buffered_key(&mut input).unwrap()), event);
        assert_eq!(input, b"x");
    }
}

#[test]
fn focus_sequences_stay_atomic() {
    let mut pipe = &b"\x1b[I\x1b[O"[..];
    assert_eq!(buffered_key(&mut pipe).unwrap(), b"\x1b[I");
    assert_eq!(buffered_key(&mut pipe).unwrap(), b"\x1b[O");
}
