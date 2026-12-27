#![deny(unsafe_code)]
//! The actor's Frame contains plain PTY text. Keep a second, private display
//! channel in this process: a snapshot is the barrier for its host's outbox.
use super::in_server_host::{Factory, Mailbox};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, BufReader, Write},
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
};
use vibe_mux::{
    bus::parser,
    ipc::{Framing, Listener},
    protocol::TermSize,
    server::{Client, Server},
};

#[derive(Serialize, Deserialize)]
pub(super) enum Request {
    Run(String),
    Display {
        opening: String,
        size: [u16; 4],
        color: bool,
        russian: bool,
        fresh: bool,
    },
    Tick {
        key: Vec<u8>,
        resize: Option<[u16; 4]>,
    },
    Detach,
}
#[derive(Default, Serialize, Deserialize)]
pub(super) struct Reply {
    pub text: String,
    pub detached: bool,
    pub closed: bool,
    #[serde(default)]
    pub read_only: bool,
    pub name: String,
    #[serde(default)]
    pub counts: (usize, usize),
}
#[cfg(unix)]
type Stream = std::os::unix::net::UnixStream;
#[cfg(windows)]
type Stream = fs::File;
pub(super) struct Link(BufReader<Stream>, PathBuf);
impl Link {
    pub fn connect(path: &Path) -> io::Result<Self> {
        let original = path.to_owned();
        #[cfg(windows)]
        let endpoint = PathBuf::from(fs::read_to_string(path)?);
        #[cfg(windows)]
        let path = endpoint.as_path();
        Ok(Self(BufReader::new(Listener::connect(path)?), original))
    }
    pub fn reconnect(
        &mut self,
        previous: &Reply,
        size: [u16; 4],
        color: bool,
        russian: bool,
    ) -> io::Result<Reply> {
        let mut next = Self::connect(&self.1)?;
        let name = previous.name.replace('\'', "'\\''");
        if name.is_empty() || name.contains(char::is_control) {
            return Err(io::Error::other("invalid session"));
        }
        next.run(&format!(
            "attach-session {} -t '{name}'",
            if previous.read_only { "-r" } else { "" }
        ))?;
        let frame = next.ask(Request::Display {
            opening: String::new(),
            size,
            color,
            russian,
            fresh: false,
        })?;
        *self = next;
        Ok(frame)
    }
    pub fn ask(&mut self, req: Request) -> io::Result<Reply> {
        send(self.0.get_mut(), &req)?;
        let result: Result<Reply, String> =
            serde_json::from_value(Framing::Length.receive(&mut self.0)?)?;
        result.map_err(io::Error::other)
    }
    pub fn run(&mut self, s: &str) -> io::Result<String> {
        Ok(self.ask(Request::Run(s.into()))?.text)
    }
}
fn send(out: impl Write, value: &impl Serialize) -> io::Result<()> {
    Framing::Length.send(out, &serde_json::to_value(value)?)
}
#[cfg(all(test, unix))]
#[test]
fn reconnect_preserves_view_only_without_replaying_input() -> io::Result<()> {
    let tmp = tempfile::tempdir()?;
    let listener = Listener::bind(&tmp.path().join("s"), "retry")?;
    let mut link = Link::connect(&listener.endpoint)?;
    drop(listener.accept()?);
    assert!(link.run("list-sessions").is_err());
    let peer = thread::spawn(move || -> io::Result<()> {
        let mut reader = BufReader::new(listener.accept()?);
        for display in [false, true] {
            let req: Request = serde_json::from_value(Framing::Length.receive(&mut reader)?)?;
            if display {
                assert!(matches!(
                    req,
                    Request::Display {
                        size: [120, 36, 0, 0],
                        fresh: false,
                        russian: true,
                        ..
                    }
                ));
            } else {
                assert!(matches!(req,Request::Run(cmd) if cmd == "attach-session -r -t 'demo'"));
            }
            send(reader.get_mut(), &Ok::<_, String>(Reply::default()))?;
        }
        Ok(())
    });
    let previous = Reply {
        name: "demo".into(),
        read_only: true,
        ..Default::default()
    };
    link.reconnect(&previous, [120, 36, 0, 0], true, true)?;
    peer.join().unwrap()
}
struct Peer {
    client: Client,
    factory: Factory,
    mailbox: Option<Mailbox>,
    stop: mpsc::Sender<()>,
}
impl Peer {
    fn serve(mut self, stream: Stream) -> io::Result<()> {
        #[cfg(unix)]
        stream.set_read_timeout(None)?;
        let mut reader = BufReader::new(stream);
        loop {
            let request = serde_json::from_value(Framing::Length.receive(&mut reader)?)?;
            let kill = matches!(&request,Request::Run(s) if parser::parse(s).is_ok_and(|v|v.commands.iter().any(|c|c.spec.name=="kill-server")));
            let result = self.handle(request).map_err(|e| e.to_string());
            let done = kill && result.is_ok();
            let sent = send(reader.get_mut(), &result);
            if done {
                let _ = self.stop.send(());
                return sent;
            }
            sent?;
        }
    }
    fn handle(&mut self, request: Request) -> io::Result<Reply> {
        // An end frame is terminal: a second snapshot can only lose the reason.
        macro_rules! frame {
            ($request:expr) => {{
                let frame = $request?;
                if let Some(end) = frame.ended {
                    return Ok(Reply {
                        detached: true,
                        closed: end.closed,
                        name: end.session,
                        ..Default::default()
                    });
                }
                if frame.view_only_notice {
                    self.mail()?.lock().unwrap().blocked = true;
                }
                frame.client
            }};
        }
        match request {
            Request::Run(script) => {
                return Ok(Reply {
                    text: self.client.execute(&script)?,
                    ..Reply::default()
                });
            }
            Request::Display {
                opening,
                size,
                color,
                russian,
                fresh,
            } => {
                let id = frame!(self.client.resize(dimensions(size)));
                let mail = self.factory.lookup(id)?;
                let mut m = mail.lock().unwrap();
                m.opening = Some(opening);
                m.color = color;
                m.russian = russian;
                drop(m);
                self.mailbox = Some(mail);
                self.defaults(fresh)?;
            }
            Request::Tick { key, resize } => {
                if let Some(size) = resize {
                    frame!(self.client.resize(dimensions(size)));
                }
                if matches!(key.as_slice(), b"\x1b[I" | b"\x1b[O") || key.starts_with(b"\x1b[<") {
                    frame!(self.client.input(&key));
                } else {
                    self.mail()?.lock().unwrap().key = key;
                }
            }
            Request::Detach => {
                return Ok(Reply {
                    detached: true,
                    ..Reply::default()
                });
            }
        }
        frame!(self.client.snapshot());
        let effects = std::mem::take(&mut self.mail()?.lock().unwrap().effects);
        if !effects.bytes.is_empty() {
            // Escape the actor's own prefix when the shell chose literal C-b.
            let bytes = if effects.bytes == [2] {
                &[2, 2][..]
            } else {
                &effects.bytes
            };
            frame!(self.client.input(bytes));
        }
        if let Some(script) = effects.script {
            if effects.prompt {
                // User commands must bypass the option inspector’s metadata requests.
                if let Err(e) = self.client.execute(&script) {
                    self.mail()?.lock().unwrap().command_error = Some(e.to_string());
                }
            } else if matches!(script.as_str(), "show-options" | "show-options -H")
                || [
                    "-g", "-gu", "-s", "-su", "-w", "-wu", "-p", "-pu", "-gw", "-gp", "-gwu",
                    "-gpu",
                ]
                .iter()
                .any(|flag| script.starts_with(&format!("set-option {flag} ")))
            {
                if script == "show-options -H" {
                    self.mail()?.lock().unwrap().metadata = true;
                }
                let result = if matches!(script.as_str(), "show-options" | "show-options -H") {
                    Ok(String::new())
                } else {
                    self.client.execute(&script)
                };
                let text = match result.and_then(|_| {
                    if !self.mail()?.lock().unwrap().metadata {
                        return self.client.execute("show-options");
                    }
                    // Runtime-only names are enumerated only at their own scope.
                    // Append scoped results last so inherited rows yield to overrides.
                    let mut text = self.client.execute("show-options -H")?;
                    for query in ["show-options -Hw", "show-options -Hp", "show-options -Hs"] {
                        if let Ok(rows) = self.client.execute(query) {
                            text.push('\n');
                            text.push_str(&rows);
                        }
                    }
                    Ok(text)
                }) {
                    Ok(text) => text,
                    Err(e) => format!("Error: {e}"),
                };
                self.mail()?.lock().unwrap().options = Some(text);
            } else {
                self.client.execute(&script)?;
            }
            if script.starts_with("switch-client") {
                self.defaults(false)?;
            }
        }
        if !effects.bytes.is_empty() || effects.refresh {
            frame!(self.client.snapshot());
        }
        let mut m = self.mail()?.lock().unwrap();
        Ok(Reply {
            text: std::mem::take(&mut m.frame),
            name: m.name.clone(),
            counts: m.counts,
            detached: effects.detach,
            closed: false,
            read_only: m.read_only,
        })
    }
    fn mail(&self) -> io::Result<&Mailbox> {
        self.mailbox
            .as_ref()
            .ok_or_else(|| io::Error::other("not attached"))
    }
    fn defaults(&mut self, fresh: bool) -> io::Result<()> {
        if self.mail()?.lock().unwrap().read_only {
            return Ok(());
        }
        // Unlike show-options, format expansion includes explicit values only.
        if self
            .client
            .execute("display-message -p '#{base-index}'")?
            .trim()
            .is_empty()
        {
            self.client.execute("set-option -o base-index 1")?;
            if fresh {
                self.client.execute("move-window -t :1")?;
            }
        }
        Ok(())
    }
}
fn dimensions([cols, rows, xpixel, ypixel]: [u16; 4]) -> TermSize {
    TermSize {
        cols,
        rows,
        xpixel,
        ypixel,
    }
}
struct Published(PathBuf);
impl Drop for Published {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[allow(unused_mut)]
pub(super) fn serve(path: &Path, config: Option<&String>) -> io::Result<()> {
    let root = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    vibe_mux::private(root)?;
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path.with_extension("vmx-lock"))?;
    lock.try_lock().map_err(io::Error::other)?;
    let factory = Factory::default();
    let server = Server::start_relay(
        root,
        vec![],
        Box::new(factory.clone()),
        vibe_mux::model::options::config_path(),
        Some(path.into()),
    )?;
    if let Some(file) = config {
        let mut c = Client::connect(&server.endpoint)?;
        for line in fs::read_to_string(file)?
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with('#'))
        {
            if parser::parse(line)
                .map_err(io::Error::other)?
                .commands
                .iter()
                .any(|c| c.spec.name == "kill-server")
            {
                return Err(io::Error::other("kill-server in startup file"));
            }
            c.execute(line)?;
        }
    }
    let mut listener = Listener::bind(root, &vibe_mux::nonce()?)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        if let Ok(meta) = path.symlink_metadata() {
            if !meta.file_type().is_socket() || Listener::connect(path).is_ok() {
                return Err(io::ErrorKind::AddrInUse.into());
            }
            fs::remove_file(path)?;
        }
        fs::hard_link(&listener.endpoint, path)?;
    }
    #[cfg(windows)]
    fs::write(path, listener.endpoint.to_string_lossy().as_bytes())?;
    let published = Published(path.into());
    let (tx, rx) = mpsc::channel();
    let endpoint = server.endpoint.clone();
    #[cfg(windows)]
    let wake = listener.shutdown_handle();
    let accept = thread::spawn(move || {
        while let Ok(stream) = listener.accept() {
            let Ok(client) = Client::connect(&endpoint) else {
                break;
            };
            let peer = Peer {
                client,
                factory: factory.clone(),
                mailbox: None,
                stop: tx.clone(),
            };
            thread::spawn(move || {
                let _ = peer.serve(stream);
            });
        }
    });
    while !server.is_finished() {
        match rx.recv_timeout(std::time::Duration::from_millis(100)) {
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            _ => break,
        }
    }
    drop(server);
    #[cfg(unix)]
    let _ = Listener::connect(path);
    #[cfg(windows)]
    let _ = wake();
    let _ = accept.join();
    drop(published);
    Ok(())
}
