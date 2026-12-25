use crate::{
    ipc::{Framing, Listener},
    protocol::*,
};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, BufReader},
    path::Path,
    sync::mpsc,
    thread,
};
#[cfg(unix)]
type Stream = std::os::unix::net::UnixStream;
#[cfg(windows)]
type Stream = std::fs::File;

#[derive(Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub(super) enum Request {
    Attach {
        session: u64,
        size: [u16; 4],
        read_only: bool,
        ignore_size: bool,
        tier_t3: bool,
        is_ui_client: bool,
        label: String,
    },
    Resize {
        size: [u16; 4],
    },
    Input {
        bytes: Vec<u8>,
    },
    Execute {
        script: String,
    },
    Snapshot,
    Detach,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClientEnd {
    pub session: String,
    pub closed: bool,
}
#[derive(Serialize, Deserialize, Debug, Default)]
pub struct Frame {
    pub client: u64,
    pub pid: Option<u32>,
    pub owner: Option<u64>,
    pub desktop: [u16; 2],
    /// Cell dimensions followed by whole-area pixel dimensions.
    pub viewport: [u16; 4],
    pub pty: [u16; 4],
    pub screen: String,
    #[serde(default)]
    pub ended: Option<ClientEnd>,
    #[serde(default)]
    pub view_only_notice: bool,
}
pub(super) fn dimensions(s: TermSize) -> [u16; 4] {
    [s.cols, s.rows, s.xpixel, s.ypixel]
}
pub(super) enum Message {
    Open,
    Request(ClientId, Request, mpsc::Sender<Result<Frame, String>>),
    Closed(ClientId),
    Stop,
}
#[allow(unused_mut)]
pub(super) fn listen(mut listener: Listener, tx: mpsc::SyncSender<Message>) {
    for number in 1.. {
        let stream = match listener.accept() {
            Ok(s) => s,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::Interrupted | io::ErrorKind::PermissionDenied
                ) =>
            {
                continue;
            }
            Err(_) => break,
        };
        if tx.send(Message::Open).is_err() {
            break;
        }
        let sender = tx.clone();
        let _ = thread::Builder::new()
            .name("mux-peer".into())
            .spawn(move || {
                let id = ClientId(number);
                let _ = serve(stream, id, &sender);
                let _ = sender.send(Message::Closed(id));
            });
    }
}
fn serve(stream: Stream, id: ClientId, tx: &mpsc::SyncSender<Message>) -> io::Result<()> {
    #[cfg(unix)]
    stream.set_read_timeout(None)?;
    let mut reader = BufReader::new(stream);
    loop {
        let req = serde_json::from_value(Framing::Length.receive(&mut reader)?)?;
        let done = matches!(req, Request::Detach);
        let (reply, rx) = mpsc::channel();
        tx.send(Message::Request(id, req, reply))
            .map_err(|_| io::ErrorKind::BrokenPipe)?;
        let result = rx.recv().map_err(|_| io::ErrorKind::BrokenPipe)?;
        Framing::Length.send(reader.get_mut(), &serde_json::to_value(result)?)?;
        if done {
            return Ok(());
        }
    }
}

/// One ordered request/reply stream. Dropping it detaches without closing the PTY.
pub struct Client(BufReader<Stream>);
impl Client {
    /// Connect without attaching a display. Commands share this client identity.
    pub fn connect(endpoint: &Path) -> io::Result<Self> {
        Ok(Self(BufReader::new(Listener::connect(endpoint)?)))
    }
    pub fn execute(&mut self, script: &str) -> io::Result<String> {
        self.request(Request::Execute {
            script: script.into(),
        })
        .map(|frame| frame.screen)
    }
    pub fn attach(
        endpoint: &Path,
        session: SessionId,
        caps: ClientCapabilities,
    ) -> io::Result<(Self, Frame)> {
        let mut client = Self(BufReader::new(Listener::connect(endpoint)?));
        let frame = client.request(Request::Attach {
            session: session.0,
            size: dimensions(caps.size),
            read_only: caps.read_only,
            ignore_size: caps.ignore_size,
            tier_t3: caps.tier_t3,
            is_ui_client: caps.is_ui_client,
            label: caps.label,
        })?;
        Ok((client, frame))
    }
    fn request(&mut self, req: Request) -> io::Result<Frame> {
        Framing::Length.send(self.0.get_mut(), &serde_json::to_value(req)?)?;
        let result: Result<Frame, String> =
            serde_json::from_value(Framing::Length.receive(&mut self.0)?)?;
        result.map_err(io::Error::other)
    }
    pub fn snapshot(&mut self) -> io::Result<Frame> {
        self.request(Request::Snapshot)
    }
    pub fn resize(&mut self, size: TermSize) -> io::Result<Frame> {
        self.request(Request::Resize {
            size: dimensions(size),
        })
    }
    pub fn input(&mut self, bytes: &[u8]) -> io::Result<Frame> {
        self.request(Request::Input {
            bytes: bytes.to_vec(),
        })
    }
    pub fn detach(self) -> io::Result<()> {
        self.detach_frame().map(drop)
    }
    pub fn detach_frame(mut self) -> io::Result<Frame> {
        self.request(Request::Detach)
    }
}
