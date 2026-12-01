//! Minimal BEP-3 tracker: only numeric IPv4 loopback peers are ever advertised.
use std::collections::BTreeMap;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use axum::extract::{RawQuery, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Router, body::Bytes};

#[derive(Clone, Debug)]
pub struct Announce {
    pub info_hash: Vec<u8>,
    pub peer_id: Vec<u8>,
    pub port: u16,
}

#[derive(Default)]
struct TrackerState {
    calls: usize,
    peers: BTreeMap<(Vec<u8>, Vec<u8>), u16>,
    announces: Vec<Announce>,
}

pub struct Tracker {
    pub url: String,
    state: Arc<Mutex<TrackerState>>,
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Tracker {
    pub fn start() -> Self {
        let state = Arc::new(Mutex::new(TrackerState::default()));
        let server_state = state.clone();
        let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel(1);
        let (shutdown, shutdown_rx) = tokio::sync::oneshot::channel();
        let thread = std::thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(async move {
                    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                        .await
                        .unwrap();
                    ready_tx.send(listener.local_addr().unwrap()).unwrap();
                    let app = Router::new()
                        .route("/announce", get(announce))
                        .with_state(server_state);
                    axum::serve(listener, app)
                        .with_graceful_shutdown(async {
                            let _ = shutdown_rx.await;
                        })
                        .await
                        .unwrap();
                });
        });
        let addr: SocketAddr = ready_rx.recv().unwrap();
        assert!(addr.ip().is_loopback());
        Self {
            url: format!("http://{addr}/announce"),
            state,
            shutdown: Some(shutdown),
            thread: Some(thread),
        }
    }

    pub fn calls(&self) -> usize {
        self.state.lock().unwrap().calls
    }

    pub fn announces(&self) -> Vec<Announce> {
        self.state.lock().unwrap().announces.clone()
    }
}

impl Drop for Tracker {
    fn drop(&mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap();
        }
    }
}

async fn announce(
    State(state): State<Arc<Mutex<TrackerState>>>,
    RawQuery(query): RawQuery,
) -> Result<Bytes, StatusCode> {
    let mut state = state.lock().unwrap();
    state.calls += 1;
    // URL form parsers decode binary info_hash as UTF-8. BEP-3 requires raw bytes.
    let fields = query
        .unwrap_or_default()
        .split('&')
        .filter_map(|field| field.split_once('='))
        .map(|(key, value)| Ok((key.to_owned(), unescape(value)?)))
        .collect::<Result<BTreeMap<_, _>, StatusCode>>()?;
    let value = |key: &str| fields.get(key).cloned().ok_or(StatusCode::BAD_REQUEST);
    let info_hash = value("info_hash")?;
    let peer_id = value("peer_id")?;
    let port = String::from_utf8(value("port")?)
        .map_err(|_| StatusCode::BAD_REQUEST)?
        .parse::<u16>()
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    if info_hash.len() != 20 || peer_id.len() != 20 || port == 0 {
        return Err(StatusCode::BAD_REQUEST);
    }
    // Never honor a caller-supplied non-loopback peer address.
    if fields.get("ip").is_some_and(|ip| ip != b"127.0.0.1") {
        return Err(StatusCode::BAD_REQUEST);
    }
    let key = (info_hash.clone(), peer_id.clone());
    state.announces.push(Announce {
        info_hash: info_hash.clone(),
        peer_id: peer_id.clone(),
        port,
    });
    if fields.get("event").is_some_and(|event| event == b"stopped") {
        state.peers.remove(&key);
    } else {
        state.peers.insert(key, port);
    }
    let mut peers = Vec::new();
    for ((hash, id), port) in &state.peers {
        if hash == &info_hash && id != &peer_id {
            peers.extend_from_slice(&Ipv4Addr::LOCALHOST.octets());
            peers.extend_from_slice(&port.to_be_bytes());
        }
    }
    let mut response = b"d8:intervali1e12:min intervali1e5:peers".to_vec();
    response.extend_from_slice(format!("{}:", peers.len()).as_bytes());
    response.extend_from_slice(&peers);
    response.push(b'e');
    Ok(Bytes::from(response))
}

fn unescape(value: &str) -> Result<Vec<u8>, StatusCode> {
    let mut bytes = value.bytes();
    let mut decoded = Vec::with_capacity(value.len());
    while let Some(byte) = bytes.next() {
        decoded.push(match byte {
            b'%' => {
                let hi = bytes.next().ok_or(StatusCode::BAD_REQUEST)?;
                let lo = bytes.next().ok_or(StatusCode::BAD_REQUEST)?;
                let hex = |b: u8| (b as char).to_digit(16).ok_or(StatusCode::BAD_REQUEST);
                (hex(hi)? * 16 + hex(lo)?) as u8
            }
            b'+' => b' ',
            byte => byte,
        });
    }
    Ok(decoded)
}
