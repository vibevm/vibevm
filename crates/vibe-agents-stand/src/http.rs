#![deny(unsafe_code)]
use super::*;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};
#[derive(Debug, Clone)]
pub struct Exchange {
    pub path: String,
    pub request: V,
    pub status: u16,
    pub reply: String,
    pub unsupported: Option<String>,
}
struct State {
    scripts: Catalogue,
    key: String,
    scale: f64,
    cli: String,
    log: Mutex<Vec<Exchange>>,
    attempts: Mutex<BTreeMap<String, usize>>,
    closed: AtomicBool,
}
pub struct Stand {
    pub address: SocketAddr,
    state: Arc<State>,
    listener: Option<thread::JoinHandle<()>>,
}
impl Stand {
    pub fn start(dir: impl AsRef<Path>, scale: f64, cli: &str) -> io::Result<Self> {
        if !scale.is_finite() || scale < 0. {
            return Err(io::Error::other("invalid time scale"));
        }
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?;
        let mut key = [0; 32];
        getrandom::fill(&mut key).map_err(|_| io::Error::other("random source"))?;
        let state = Arc::new(State {
            scripts: load(dir)?,
            key: format!("{:x}", Sha256::digest(key)),
            scale,
            cli: cli.into(),
            log: Mutex::default(),
            attempts: Mutex::default(),
            closed: AtomicBool::new(false),
        });
        let st = state.clone();
        let listener = thread::spawn(move || {
            let mut jobs: Vec<thread::JoinHandle<()>> = vec![];
            for client in listener.incoming().flatten() {
                if st.closed.load(Ordering::Acquire) {
                    break;
                }
                let shared = st.clone();
                jobs.retain(|j| !j.is_finished());
                if jobs.len() < 64 {
                    jobs.push(thread::spawn(move || {
                        let _ = shared.handle(client);
                    }));
                }
            }
            for job in jobs {
                let _ = job.join();
            }
        });
        Ok(Self {
            address,
            state,
            listener: Some(listener),
        })
    }
    pub fn token(&self) -> &str {
        &self.state.key
    }
    pub fn transcript(&self) -> Vec<Exchange> {
        self.state.log.lock().unwrap().clone()
    }
}
impl Drop for Stand {
    fn drop(&mut self) {
        self.state.closed.store(true, Ordering::Release);
        let _ = TcpStream::connect(self.address);
        if let Some(h) = self.listener.take() {
            let _ = h.join();
        }
    }
}
impl State {
    fn pause(&self, seconds: f64) -> io::Result<()> {
        let mut left =
            Duration::try_from_secs_f64(seconds * self.scale).map_err(io::Error::other)?;
        while !left.is_zero() {
            if self.closed.load(Ordering::Acquire) {
                return Err(io::Error::other("closing"));
            }
            let slice = left.min(Duration::from_millis(25));
            thread::sleep(slice);
            left -= slice
        }
        Ok(())
    }
    fn handle(&self, mut socket: TcpStream) -> io::Result<()> {
        socket.set_read_timeout(Some(Duration::from_secs(5)))?;
        socket.set_write_timeout(Some(Duration::from_secs(5)))?;
        let mut input = BufReader::new(&socket);
        let mut header = String::new();
        while !header.ends_with("\r\n\r\n") {
            if (&mut input).take(65536).read_line(&mut header)? == 0 || header.len() > 65536 {
                return Err(io::Error::other("invalid headers"));
            }
        }
        let mut first = header.split_whitespace();
        let method = first.next().unwrap_or_default();
        let path = first.next().unwrap_or_default().split('?').next().unwrap();
        let mut auth = false;
        let mut len = 0;
        let mut chunked = false;
        for (name, value) in header.lines().filter_map(|s| s.split_once(':')) {
            let v = value.trim();
            match name.to_lowercase().as_str() {
                "authorization" => auth |= v.strip_prefix("Bearer ") == Some(&self.key),
                "x-api-key" => auth |= v == self.key,
                "content-length" => len = v.parse().map_err(io::Error::other)?,
                "transfer-encoding" => chunked = v.eq_ignore_ascii_case("chunked"),
                _ => {}
            }
        }
        let mut data = vec![];
        loop {
            if chunked {
                let mut size = String::new();
                (&mut input).take(128).read_line(&mut size)?;
                len = usize::from_str_radix(size.trim(), 16).map_err(io::Error::other)?
            }
            if len == 0 {
                break;
            }
            if len > 16 * 1024 * 1024 - data.len() {
                return Err(io::Error::other("body too large"));
            }
            let offset = data.len();
            data.resize(offset + len, 0);
            input.read_exact(&mut data[offset..])?;
            if !chunked {
                break;
            }
            input.read_exact(&mut [0; 2])?
        }
        let req = serde_json::from_slice::<V>(&data).unwrap_or_default();
        let mut status = 200;
        let mut extra = String::new();
        let mut stream = false;
        let mut r = Reply::default();
        let frames = if !auth {
            status = 401;
            vec![json!({"error":{"message":"unauthorized"}}).to_string()]
        } else if method == "GET" && path == "/v1/models" {
            vec![json!({"object":"list","data":self.scripts.keys().map(|n|json!({"id":format!("stand-{n}"),"object":"model","created":1,"owned_by":"local"})).collect::<Vec<_>> ()}).to_string()]
        } else if method == "POST"
            && matches!(
                path,
                "/v1/messages" | "/v1/responses" | "/v1/chat/completions"
            )
            && req.is_object()
        {
            let t = turn(&req);
            if let Some(script) = self.scripts.get(&t.slug) {
                let k = format!("{path}:{:x}", Sha256::digest(&data));
                let attempt = {
                    let mut counts = self.attempts.lock().unwrap();
                    let n = counts.entry(k).or_default();
                    *n += 1;
                    *n - 1
                };
                r = play(script, &t, &req, &self.cli, attempt);
                if let Some((code, headers)) = &r.error {
                    status = *code;
                    for (k, v) in headers {
                        extra += &format!("{k}: {v}\r\n")
                    }
                    let kind = match status {
                        429 if headers.contains_key("X-RateLimit-Reset") => "usage_limit_reached",
                        401 => "authentication_error",
                        429 => "rate_limit_error",
                        400 => "invalid_request_error",
                        529 => "overloaded_error",
                        _ => "api_error",
                    };
                    vec![json!({"type":"error","error":{"type":kind,"message":r.text,"code":if status==400{"context_length_exceeded"}else{kind}}}).to_string()]
                } else {
                    stream = req["stream"] == true;
                    wire::encode(path, &req["model"], &r, stream)
                }
            } else {
                status = 404;
                vec!["{\"error\":\"unknown scenario\"}".into()]
            }
        } else {
            status = 404;
            vec!["{}".into()]
        };
        let mime = if stream {
            "text/event-stream"
        } else {
            "application/json"
        };
        let total: usize = frames.iter().map(String::len).sum();
        let mut left = r.cut.unwrap_or(total).min(total);
        let clean = |s: &str| s.replace(&self.key, "[redacted]");
        let reply = frames.concat();
        let exchange = Exchange {
            path: clean(path),
            request: serde_json::from_str(&clean(&req.to_string()))?,
            status,
            reply: clean(&String::from_utf8_lossy(&reply.as_bytes()[..left])),
            unsupported: r.na,
        };
        self.log.lock().unwrap().push(exchange);
        self.pause(r.delay)?;
        let label = if status == 200 { "OK" } else { "Error" };
        write!(
            socket,
            "HTTP/1.1 {status} {label}\r\nContent-Type: {mime}\r\nContent-Length: {total}\r\n{extra}Connection: close\r\n\r\n"
        )?;
        self.pause(r.stall)?;
        let paced = |f: &str| {
            f.contains("text_delta")
                || f.contains("output_text.delta")
                || f.contains("\"delta\":{\"content\"")
        };
        let ticks = frames.iter().filter(|s| paced(s)).count().max(1);
        for f in frames {
            if r.rate > 0. && (!stream || paced(&f)) {
                self.pause(r.text.chars().count() as f64 / r.rate / ticks as f64)?
            }
            let n = f.len().min(left);
            socket.write_all(&f.as_bytes()[..n])?;
            left -= n;
            if left == 0 {
                break;
            }
        }
        Ok(())
    }
}
