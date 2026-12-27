#![deny(unsafe_code)]
use super::{
    relay::{self, Link},
    terminal,
};
#[cfg(unix)]
use std::process::{Command, Stdio};
use std::{
    env,
    io::{self, Write},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};
use vibe_mux::bus::parser;

fn quote(word: &str) -> String {
    if word == ";" {
        return word.into();
    }
    format!("'{}'", word.replace('\'', "'\\''"))
}
fn socket(name: Option<String>, path: Option<String>) -> io::Result<PathBuf> {
    if let Some(path) = path {
        return std::path::absolute(path);
    }
    if name.is_none()
        && let Ok(service) = env::var("TMUX")
        && let Some((rest, session)) = service.rsplit_once(',')
        && let Some((socket, pid)) = rest.rsplit_once(',')
        && session.parse::<u64>().is_ok()
        && pid.parse::<u32>().is_ok()
        && Path::new(socket).is_absolute()
    {
        return Ok(socket.into());
    }
    let name = name.unwrap_or_else(|| "default".into());
    if name.is_empty()
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
    {
        return Err(io::Error::other("invalid socket name"));
    }
    let root = env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let user = env::var("USER")
                .or_else(|_| env::var("USERNAME"))
                .unwrap_or_default();
            env::temp_dir().join(format!("vibemux-{}", user.replace(['/', '\\'], "_")))
        });
    Ok(root.join("vibemux").join(format!("{name}.sock")))
}
fn connect(path: &Path, start: bool, config: Option<String>) -> io::Result<Link> {
    match Link::connect(path) {
        Ok(link) => return Ok(link),
        Err(e)
            if !start
                || !matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
                ) =>
        {
            return Err(e);
        }
        _ => {}
    }
    #[cfg(unix)]
    let mut server = {
        use std::os::unix::process::CommandExt;
        let mut cmd = Command::new(env::current_exe()?);
        cmd.arg("--serve")
            .arg(path)
            .args(config)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0);
        cmd.spawn()?
    };
    #[cfg(windows)]
    {
        let exe = env::current_exe()?;
        let mut raw: Vec<&std::ffi::OsStr> =
            vec![std::ffi::OsStr::new("--serve"), path.as_os_str()];
        if let Some(ref cfg) = config {
            raw.push(std::ffi::OsStr::new(cfg));
        }
        vibe_mux::ipc::spawn_detached(&exe, &raw)?;
    }
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(link) = Link::connect(path) {
            return Ok(link);
        }
        #[cfg(unix)]
        if server.try_wait()?.is_some() {
            return Err(io::Error::other("server startup failed"));
        }
        if Instant::now() >= until {
            return Err(io::Error::other("server startup failed"));
        }
        thread::sleep(Duration::from_millis(10));
    }
}

pub(super) fn settings_path() -> Option<PathBuf> {
    env::var_os("VIBEMUX_SETTINGS")
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("VIBE_SETTINGS")
                .filter(|p| !p.is_empty())
                .map(PathBuf::from)
                .or_else(|| {
                    env::var_os("HOME")
                        .or_else(|| env::var_os("USERPROFILE"))
                        .map(|p| PathBuf::from(p).join(".vibe"))
                })
                .map(|p| p.join("settings.toml"))
        })
        .filter(|p| p.is_absolute())
}

pub(super) fn bare(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with("-")
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_+-".contains(&c))
}
use vibe_settings::vibemux::executable;
pub(super) fn save_local(key: &[&str], value: serde_json::Value) -> io::Result<()> {
    let path = settings_path().ok_or(io::ErrorKind::InvalidInput)?;
    let source = match std::fs::read_to_string(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        result => result?,
    };
    use crate::services::settings::VibemuxSettings;
    if key == ["mouse"]
        && VibemuxSettings::load_for_dir(&source, &env::current_dir()?)
            .and_then(|mut prefs| prefs.save_repository_mouse(value.as_bool()))
            .map_err(io::Error::other)?
    {
        return Ok(());
    }
    let mut settings = VibemuxSettings::load_user(&source).map_err(io::Error::other)?;
    settings.set_local(key, value).map_err(io::Error::other)?;
    std::fs::create_dir_all(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    settings.save(&path).map_err(io::Error::other)
}
fn configured_views() -> super::views::Views {
    let mut views = super::views::Views::default();
    views.load_config(crate::shell::host::Display {
        width: 0,
        height: 0,
        tier: vibe_tui_kit::UiTier::T0,
        lang: vibe_tui_kit::UiLang::En,
    });
    views
}

pub fn run(args: Vec<String>) -> io::Result<()> {
    if args.first().is_some_and(|s| s == "--serve") {
        return relay::serve(
            Path::new(args.get(1).ok_or(io::ErrorKind::InvalidInput)?),
            args.get(2),
        );
    }
    let mut n = 0;
    while let Some(opt) = args.get(n).filter(|s| s.starts_with('-')) {
        if opt == "--" {
            n += 1;
            break;
        }
        if !matches!(opt.as_bytes().get(1), Some(b'L' | b'S' | b'f')) {
            return Err(io::Error::other(format!("unknown option {opt}")));
        }
        n += if opt.len() == 2 { 2 } else { 1 };
    }
    let command = args.get(n..).ok_or(io::ErrorKind::InvalidInput)?;
    if let [verb, key, program] = command
        && verb == "set"
    {
        use serde_json::json;
        match key.strip_prefix("vibemux.").unwrap_or(key) {
            "restore.program" => {
                if !program.is_empty() && !executable(program) {
                    return Err(io::Error::other(format!(
                        "Invalid program {program:?}: expected a bare executable on PATH"
                    )));
                }
                return save_local(&["restore", "program"], json!(program));
            }
            "restore.allow_list" => {
                let names: Vec<String> = serde_json::from_str(program)?;
                return save_local(&["restore", "allow_list"], json!(names));
            }
            "theme" => return save_local(&["theme"], json!(program)),
            name @ ("tmux_shim" | "mouse") if key.starts_with("vibemux.") => {
                return save_local(
                    &[name],
                    json!(program.parse::<bool>().map_err(io::Error::other)?),
                );
            }
            _ => (),
        }
    }
    // Settings is a client opening mode, not a command for the server parser.
    let settings = matches!(command, [verb] if verb == "settings");
    let smart = command.is_empty() || settings;
    let input = if smart { &args[..n] } else { &args };
    let mut words: Vec<_> = input.iter().map(|s| quote(s)).collect();
    if smart {
        words.push("list-sessions".into())
    }
    let inv = parser::parse(&words.join(" ")).map_err(io::Error::other)?;
    let first = inv.commands.first().ok_or(io::ErrorKind::InvalidInput)?;
    let path = socket(inv.socket_name, inv.socket_path)?;
    let start = smart || matches!(first.spec.name, "new-session" | "start-server");
    let mut link = connect(&path, start, inv.config)?;
    let mut opening = "desktop";
    let mut fresh = false;
    let script = if smart {
        let list = link.run("list-sessions -F '#{session_id} #{session_attached}'")?;
        let rows: Vec<_> = list.lines().collect();
        if let Some(row) = rows.first() {
            if rows.len() > 1 {
                opening = "sessions"
            } else if row.ends_with(" 0") {
                opening = "welcome"
            }
            format!(
                "attach-session -t {}",
                row.split_whitespace().next().unwrap()
            )
        } else {
            fresh = true;
            configured_views().fresh_session()
        }
    } else {
        fresh = first.spec.name == "new-session" && !first.has('d');
        // Use the same shim builder as interactive spawns, including aliases and command lists.
        for (command, group) in inv
            .commands
            .iter()
            .zip(words[n..].split_mut(|w| w == ";").filter(|g| !g.is_empty()))
        {
            if matches!(
                command.spec.name,
                "new-session" | "new-window" | "split-window"
            ) {
                let mut pending = super::in_server_host::Pending {
                    script: Some(command.spec.name.into()),
                    ..Default::default()
                };
                configured_views().child_path(&mut pending);
                group[0] = pending.script.unwrap();
            }
        }
        words[n..].join(" ")
    };
    let result = link.run(&script)?;
    io::stdout().write_all(result.as_bytes())?;
    if inv.commands.iter().any(|c| c.spec.name == "kill-server") {
        let limit = Instant::now() + Duration::from_secs(5);
        while path.exists() {
            if Instant::now() >= limit {
                return Err(io::Error::other("server shutdown timed out"));
            }
            thread::sleep(Duration::from_millis(10));
        }
    } else if smart || fresh || first.spec.name == "attach-session" {
        terminal::drive(link, if settings { "settings" } else { opening }, fresh)?;
    }
    Ok(())
}
