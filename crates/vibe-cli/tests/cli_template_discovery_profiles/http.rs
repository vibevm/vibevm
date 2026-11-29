use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};
#[derive(Clone)]
struct Reply(u16, Vec<u8>, Option<String>);
#[derive(Default)]
struct State {
    routes: BTreeMap<String, Reply>,
    hits: Vec<String>,
}
pub(super) struct Server {
    pub base: String,
    state: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Server {
    pub fn new() -> Self {
        let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        l.set_nonblocking(true).unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let state = Arc::new(Mutex::new(State::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let (s, quit) = (state.clone(), stop.clone());
        let worker = thread::spawn(move || {
            while !quit.load(Ordering::SeqCst) {
                let (mut socket, _) = match l.accept() {
                    Ok(v) => v,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(e) => panic!("{e}"),
                };
                socket
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut line = String::new();
                let mut reader = BufReader::new(&socket);
                if reader.read_line(&mut line).unwrap_or(0) == 0 {
                    continue;
                }
                let path = line
                    .split_whitespace()
                    .nth(1)
                    .unwrap()
                    .split('?')
                    .next()
                    .unwrap()
                    .to_string();
                loop {
                    line.clear();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                }
                let Reply(code, body, next) = {
                    let mut g = s.lock().unwrap();
                    g.hits.push(path.clone());
                    g.routes
                        .get(&path)
                        .cloned()
                        .unwrap_or(Reply(404, vec![], None))
                };
                let link = next.map_or(String::new(), |n| format!("Link: <{n}>; rel=next\r\n"));
                let _ = write!(
                    socket,
                    "HTTP/1.1 {code} Reply\r\n{link}Content-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = socket.write_all(&body);
            }
        });
        Self {
            base,
            state,
            stop,
            worker: Some(worker),
        }
    }
    pub fn put(&self, path: &str, code: u16, body: impl AsRef<[u8]>, next: Option<&str>) {
        self.state.lock().unwrap().routes.insert(
            path.into(),
            Reply(code, body.as_ref().to_vec(), next.map(str::to_owned)),
        );
    }
    pub fn hits(&self) -> Vec<String> {
        self.state.lock().unwrap().hits.clone()
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(w) = self.worker.take() {
            w.join().unwrap();
        }
    }
}
