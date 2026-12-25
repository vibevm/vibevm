use super::relay::{Link, Request};
use crate::input::{KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers as M};
use ratatui_crossterm::crossterm::{
    cursor::{Hide, Show},
    event::{self, Event},
    execute,
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::{
    env,
    io::{self, IsTerminal, Read, Write},
    time::Duration,
};
struct Raw;
impl Raw {
    fn enter() -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        let guard = Self;
        execute!(io::stdout(), EnterAlternateScreen, Hide)?;
        Ok(guard)
    }
}
impl Drop for Raw {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), Show, LeaveAlternateScreen);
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
            K::Tab => "\t",
            K::BackTab => "\x1b[Z",
            K::Esc => "\x1b",
            K::Backspace => "\x7f",
            K::Enter => "\r",
            K::Up => "\x1b[A",
            K::Down => "\x1b[B",
            K::Left => "\x1b[D",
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
        b"\x1b[B" => K::Down,
        b"\x1b[D" => K::Left,
        b"\x1b[C" => K::Right,
        b"\x1b[Z" => K::BackTab,
        [v @ 1..=26] => return KeyEvent::new(K::Char((v + 96) as char), M::CONTROL),
        _ => std::str::from_utf8(b)
            .ok()
            .and_then(|s| s.chars().next())
            .map_or(K::Null, K::Char),
    };
    KeyEvent::new(code, M::NONE)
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
    let mut pending = if tty { probe(&mut initial) } else { vec![] }.into_iter();
    let mut response = link.ask(Request::Display {
        opening: opening.into(),
        size: initial,
        color,
        russian,
        fresh,
    })?;
    let mut input = io::stdin().lock();
    loop {
        io::stdout().write_all(response.text.as_bytes())?;
        io::stdout().flush()?;
        if response.detached {
            break;
        }
        let mut key = vec![];
        let mut resize = None;
        if let Some(byte) = pending.next() {
            key.push(byte)
        } else if !tty {
            let mut byte = [0];
            if input.read(&mut byte)? == 0 {
                return Ok(());
            }
            key.push(byte[0]);
        } else if event::poll(Duration::from_millis(40))? {
            match event::read()? {
                Event::Resize(w, h) => resize = Some(size((w, h))),
                Event::Key(k) if k.kind != KeyEventKind::Release => key = bytes(k),
                _ => continue,
            }
        }
        response = link.ask(Request::Tick { key, resize })?;
    }
    drop(guard);
    let name = response.name.replace(char::is_control, " ");
    if russian {
        println!("Отключено от сессии {name}")
    } else {
        println!("[detached from {name}]")
    }
    Ok(())
}
