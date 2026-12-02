//! Live bounded BitTorrent sessions. Tests must opt into loopback-only networking.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ROUTE");
use super::{
    config::{TorrentCatalogEntry, TorrentSettings, TorrentStore},
    metainfo::{self, TorrentMetaSummary},
    runtime::SyncRuntime,
};
use crate::spot::progress::Phase;
use librqbit::{
    AddTorrent, AddTorrentOptions, AddTorrentResponse, ConnectionOptions, DhtSessionConfig,
    ListenerMode, ListenerOptions, ManagedTorrent, PeerConnectionOptions, Session, SessionOptions,
};
use std::{
    io::{Read, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr},
    num::NonZeroU32,
    path::Path,
    sync::Arc,
    time::Duration,
};

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-RESOLVE"
)]
#[derive(Debug, thiserror::Error)]
pub enum SpotTorrentError {
    #[error(
        "torrent engine failed; check session settings (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-RESOLVE)"
    )]
    Engine(String),
    #[error(
        "invalid torrent metainfo: {0}; supply a bounded single-file torrent (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-RESOLVE)"
    )]
    InvalidMetainfo(String),
    #[error(
        "torrent I/O: {0}; check local storage permissions (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-RESOLVE)"
    )]
    Io(#[from] std::io::Error),
    #[error(
        "torrent download timed out; check seed availability and timeout (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-RESOLVE)"
    )]
    Timeout,
}
fn engine_error(e: impl std::fmt::Display) -> SpotTorrentError {
    SpotTorrentError::Engine(e.to_string())
}

#[derive(Clone, Debug)]
pub struct TorrentSessionOverrides {
    pub listen_addr: Option<SocketAddr>,
    pub disable_dht: bool,
    pub disable_upnp: bool,
    pub loopback_only: bool,
    pub peer_connect_timeout: Duration,
    pub peer_read_write_timeout: Duration,
}
impl Default for TorrentSessionOverrides {
    fn default() -> Self {
        Self {
            listen_addr: None,
            disable_dht: false,
            disable_upnp: false,
            loopback_only: false,
            peer_connect_timeout: Duration::from_secs(10),
            peer_read_write_timeout: Duration::from_secs(30),
        }
    }
}
impl TorrentSessionOverrides {
    pub fn loopback_only() -> Self {
        Self {
            listen_addr: Some(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))),
            disable_dht: true,
            disable_upnp: true,
            loopback_only: true,
            ..Self::default()
        }
    }
}
#[derive(Clone, Debug)]
pub struct LiveTorrentStats {
    pub info_hash_hex: String,
    pub downloaded_bytes: u64,
    pub uploaded_bytes: u64,
    pub total_bytes: u64,
    pub progress_percent: f64,
    pub peers: usize,
    pub download_bytes_per_sec: u64,
    pub upload_bytes_per_sec: u64,
    pub state: String,
}
#[derive(Clone, Debug)]
pub struct DownloadedTorrent {
    pub bytes: Vec<u8>,
    pub info_hash_hex: String,
    pub filename: String,
    pub stats: LiveTorrentStats,
}

pub struct TorrentEngine {
    session: Arc<Session>,
    runtime: Arc<SyncRuntime>,
    overrides: TorrentSessionOverrides,
    // Keep the private peer allowlist alive for the lifetime of the session.
    _allowlist: Option<tempfile::NamedTempFile>,
}
impl TorrentEngine {
    pub fn new(
        settings: &TorrentSettings,
        output_folder: &Path,
        overrides: Option<&TorrentSessionOverrides>,
    ) -> Result<Self, SpotTorrentError> {
        let overrides = overrides.cloned().unwrap_or_else(|| {
            if cfg!(test) {
                TorrentSessionOverrides::loopback_only()
            } else {
                TorrentSessionOverrides::default()
            }
        });
        metainfo::validate_trackers(&settings.default_trackers, overrides.loopback_only)?;
        let mut allowlist = None;
        let allowlist_url = if overrides.loopback_only {
            let mut file = tempfile::NamedTempFile::new()?;
            file.write_all(b"loopback:127.0.0.0-127.255.255.255\nloopback:::1-::1\n")?;
            file.flush()?;
            let url = reqwest::Url::from_file_path(file.path())
                .map_err(|_| engine_error("invalid allowlist path"))?;
            allowlist = Some(file);
            Some(url.to_string())
        } else {
            None
        };
        let runtime = SyncRuntime::new()?;
        let requested_addr = overrides.listen_addr.unwrap_or_else(|| {
            SocketAddr::new(
                IpAddr::V4(Ipv4Addr::UNSPECIFIED),
                settings.listen_port.unwrap_or(0),
            )
        });
        if overrides.loopback_only && !requested_addr.ip().is_loopback() {
            return Err(engine_error("loopback session requires loopback listener"));
        }
        // librqbit intentionally suppresses loopback announce ports unless explicit.
        // Select an ephemeral port first so the tracker receives the real listener port.
        let auto_loopback = requested_addr.ip().is_loopback() && requested_addr.port() == 0;
        let mut attempts = 0;
        let session = loop {
            let listen_addr = if auto_loopback {
                std::net::TcpListener::bind(requested_addr)?.local_addr()?
            } else {
                requested_addr
            };
            let peer_opts = PeerConnectionOptions {
                connect_timeout: Some(overrides.peer_connect_timeout),
                read_write_timeout: Some(overrides.peer_read_write_timeout),
                ..Default::default()
            };
            let opts = SessionOptions {
                dht: (settings.dht_enabled && !overrides.disable_dht && !overrides.loopback_only)
                    .then(|| DhtSessionConfig {
                        persistence: None,
                        ..Default::default()
                    }),
                persistence: None,
                listen: Some(ListenerOptions {
                    mode: if settings.utp_enabled {
                        ListenerMode::TcpAndUtp
                    } else {
                        ListenerMode::TcpOnly
                    },
                    listen_addr,
                    announce_port: listen_addr.ip().is_loopback().then_some(listen_addr.port()),
                    enable_upnp_port_forwarding: settings.upnp_enabled
                        && !overrides.disable_upnp
                        && !overrides.loopback_only,
                    ipv4_only: listen_addr.is_ipv4(),
                    ..Default::default()
                }),
                connect: Some(ConnectionOptions {
                    peer_opts: Some(peer_opts),
                    ..Default::default()
                }),
                disable_local_service_discovery: true,
                ipv4_only: listen_addr.is_ipv4(),
                allowlist_url: allowlist_url.clone(),
                ratelimits: librqbit::limits::LimitsConfig {
                    upload_bps: rate_limit(settings.max_upload_kbps)?,
                    download_bps: rate_limit(settings.max_download_kbps)?,
                },
                trackers: settings
                    .default_trackers
                    .iter()
                    .map(|t| reqwest::Url::parse(t).map_err(engine_error))
                    .collect::<Result<_, _>>()?,
                ..Default::default()
            };
            let result = runtime.run(|_| async {
                Ok(Session::new_with_opts(output_folder.to_path_buf(), opts).await)
            })?;
            match result {
                Ok(session) => break session,
                Err(e)
                    if auto_loopback
                        && attempts < 7
                        && e.chain().any(|cause| {
                            cause
                                .downcast_ref::<std::io::Error>()
                                .is_some_and(|io| io.kind() == std::io::ErrorKind::AddrInUse)
                        }) =>
                {
                    attempts += 1;
                }
                Err(e) => return Err(engine_error(e)),
            }
        };
        Ok(Self {
            session,
            runtime,
            overrides,
            _allowlist: allowlist,
        })
    }
    pub fn listen_addr(&self) -> Option<SocketAddr> {
        self.session.listen_addr()
    }
    pub fn stop(&self) -> Result<(), SpotTorrentError> {
        self.runtime.run(|_| async {
            self.session.stop().await;
            Ok(())
        })
    }
    pub fn live_stats(&self) -> Vec<LiveTorrentStats> {
        self.session
            .with_torrents(|t| t.map(|(_, h)| snapshot(h)).collect())
    }
    pub fn start_seeding(
        &self,
        store: &TorrentStore,
        entry: &TorrentCatalogEntry,
    ) -> Result<LiveTorrentStats, SpotTorrentError> {
        let bytes = store
            .read_metainfo(&entry.info_hash)
            .map_err(engine_error)?
            .ok_or_else(|| engine_error("seed metainfo missing"))?;
        let meta = metainfo::inspect_torrent_bytes(&bytes)?;
        metainfo::validate_trackers(&meta.trackers, self.overrides.loopback_only)?;
        if meta.info_hash_hex != entry.info_hash
            || meta.filename != entry.payload_filename
            || meta.total_bytes != entry.total_bytes
        {
            return Err(engine_error("seed catalog does not match metainfo"));
        }
        let dir = store.payload_dir(&entry.info_hash).map_err(engine_error)?;
        let file = dir.join(&meta.filename);
        require_regular_payload(&file, meta.total_bytes)?;
        self.runtime.run(|_| async {
            // librqbit requires overwrite for reusing an existing seed. Its piece verification
            // remains enabled; this is never used for download destinations.
            let handle = self
                .session
                .add_torrent(
                    AddTorrent::from_bytes(bytes),
                    Some(AddTorrentOptions {
                        overwrite: true,
                        paused: entry.paused,
                        output_folder: Some(path_string(&dir)?),
                        ..Default::default()
                    }),
                )
                .await
                .map_err(engine_error)?
                .into_handle()
                .ok_or_else(|| engine_error("seed did not start"))?;
            Ok(snapshot(&handle))
        })
    }
    pub fn pause(&self, info_hash: &str) -> Result<(), SpotTorrentError> {
        self.runtime.run(|_| async {
            let handle = self.handle(info_hash)?;
            self.session.pause(&handle).await.map_err(engine_error)
        })
    }
    pub fn resume(&self, info_hash: &str) -> Result<(), SpotTorrentError> {
        self.runtime.run(|_| async {
            let handle = self.handle(info_hash)?;
            self.session.unpause(&handle).await.map_err(engine_error)
        })
    }
    pub fn remove(&self, info_hash: &str, delete_files: bool) -> Result<(), SpotTorrentError> {
        self.runtime.run(|_| async {
            let handle = self.handle(info_hash)?;
            self.session
                .delete(handle.id().into(), delete_files)
                .await
                .map_err(engine_error)
        })
    }
    fn handle(&self, info_hash: &str) -> Result<Arc<ManagedTorrent>, SpotTorrentError> {
        if info_hash.len() != 40 || !info_hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(engine_error("invalid info hash"));
        }
        let id = librqbit::api::TorrentIdOrHash::parse(info_hash).map_err(engine_error)?;
        self.session
            .get(id)
            .ok_or_else(|| engine_error("torrent not managed"))
    }
    #[allow(clippy::too_many_arguments)]
    pub fn download_once(
        settings: &TorrentSettings,
        torrent_bytes: Option<&[u8]>,
        magnet_uri: &str,
        extra_trackers: &[String],
        dest_dir: &Path,
        timeout: Duration,
        overrides: Option<&TorrentSessionOverrides>,
    ) -> Result<DownloadedTorrent, SpotTorrentError> {
        // Validate supplied metainfo before creating a session or payload file.
        let inspected = torrent_bytes
            .map(metainfo::inspect_torrent_bytes)
            .transpose()?;
        let engine = Self::new(settings, dest_dir, overrides)?;
        let result = engine.runtime.run(|events| async {
            tokio::time::timeout(
                timeout,
                engine.download(
                    torrent_bytes,
                    inspected,
                    magnet_uri,
                    extra_trackers,
                    dest_dir,
                    events,
                ),
            )
            .await
            .map_err(|_| SpotTorrentError::Timeout)?
        });
        let stopped = engine.stop();
        match result {
            Ok(value) => {
                stopped?;
                Ok(value)
            }
            Err(error) => Err(error),
        }
    }
    async fn download(
        &self,
        bytes: Option<&[u8]>,
        inspected: Option<TorrentMetaSummary>,
        magnet_uri: &str,
        extra_trackers: &[String],
        dest: &Path,
        events: std::sync::mpsc::Sender<Phase>,
    ) -> Result<DownloadedTorrent, SpotTorrentError> {
        metainfo::validate_trackers(extra_trackers, self.overrides.loopback_only)?;
        let (bytes, meta) = match (bytes, inspected) {
            (Some(bytes), Some(meta)) => (bytes.to_vec(), meta),
            _ => {
                // Resolve only metadata first. No payload storage is created until its
                // single-file name, size and pieces have passed our own validation.
                if magnet_uri.len() > 64 * 1024 || !magnet_uri.starts_with("magnet:") {
                    return Err(engine_error("expected bounded magnet URI"));
                }
                let magnet = librqbit::Magnet::parse(magnet_uri).map_err(engine_error)?;
                metainfo::validate_trackers(&magnet.trackers, self.overrides.loopback_only)?;
                let mut trackers = magnet.trackers.clone();
                trackers.extend_from_slice(extra_trackers);
                let hash = magnet
                    .as_id20()
                    .ok_or_else(|| engine_error("magnet requires BEP-3 info hash"))?;
                let magnet_uri = librqbit::Magnet::from_id20(hash, trackers, None).to_string();
                let response = self
                    .session
                    .add_torrent(
                        AddTorrent::from_url(magnet_uri),
                        Some(AddTorrentOptions {
                            list_only: true,
                            ..Default::default()
                        }),
                    )
                    .await
                    .map_err(engine_error)?;
                let AddTorrentResponse::ListOnly(resolved) = response else {
                    return Err(engine_error("magnet did not resolve metadata"));
                };
                let meta = metainfo::inspect_torrent_bytes(&resolved.torrent_bytes)?;
                (resolved.torrent_bytes.to_vec(), meta)
            }
        };
        metainfo::validate_trackers(&meta.trackers, self.overrides.loopback_only)?;
        std::fs::create_dir_all(dest)?;
        let payload = dest.join(&meta.filename);
        if std::fs::symlink_metadata(&payload).is_ok() {
            return Err(engine_error("download destination already exists"));
        }
        let handle = self
            .session
            .add_torrent(
                AddTorrent::from_bytes(bytes),
                Some(AddTorrentOptions {
                    overwrite: false,
                    output_folder: Some(path_string(dest)?),
                    trackers: Some(extra_trackers.to_vec()),
                    force_tracker_interval: self
                        .overrides
                        .loopback_only
                        .then_some(Duration::from_secs(1)),
                    ..Default::default()
                }),
            )
            .await
            .map_err(engine_error)?
            .into_handle()
            .ok_or_else(|| engine_error("download did not start"))?;
        let mut tick = tokio::time::interval(Duration::from_millis(200));
        let completion = handle.wait_until_completed();
        tokio::pin!(completion);
        loop {
            tokio::select! {
                result = &mut completion => { result.map_err(engine_error)?; break; },
                _ = tick.tick() => {
                    let stats = handle.stats();
                    let _ = events.send(Phase::TransferProgress { upload: false, filename: meta.filename.clone(), done: stats.progress_bytes, total: meta.total_bytes });
                }
            }
        }
        require_regular_payload(&payload, meta.total_bytes)?;
        let mut data = Vec::new();
        std::fs::File::open(&payload)?
            .take(metainfo::MAX_PAYLOAD_BYTES + 1)
            .read_to_end(&mut data)?;
        if data.len() as u64 != meta.total_bytes {
            return Err(engine_error("completed payload length mismatch"));
        }
        let _ = events.send(Phase::TransferProgress {
            upload: false,
            filename: meta.filename.clone(),
            done: meta.total_bytes,
            total: meta.total_bytes,
        });
        Ok(DownloadedTorrent {
            bytes: data,
            info_hash_hex: meta.info_hash_hex,
            filename: meta.filename,
            stats: snapshot(&handle),
        })
    }
}
impl Drop for TorrentEngine {
    fn drop(&mut self) {
        self.session.cancellation_token().cancel();
    }
}
fn path_string(path: &Path) -> Result<String, SpotTorrentError> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| engine_error("torrent path must be UTF-8"))
}
fn require_regular_payload(path: &Path, size: u64) -> Result<(), SpotTorrentError> {
    let meta = std::fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.len() != size || meta.len() > metainfo::MAX_PAYLOAD_BYTES {
        return Err(engine_error(
            "payload must be a regular file of expected size",
        ));
    }
    Ok(())
}
fn rate_limit(kbps: Option<u64>) -> Result<Option<NonZeroU32>, SpotTorrentError> {
    kbps.map(|v| {
        v.checked_mul(1024)
            .and_then(|v| u32::try_from(v).ok())
            .and_then(NonZeroU32::new)
            .ok_or_else(|| engine_error("invalid torrent rate limit"))
    })
    .transpose()
}
#[cfg(test)]
#[path = "engine/tests.rs"]
mod tests;

fn snapshot(handle: &Arc<ManagedTorrent>) -> LiveTorrentStats {
    let stats = handle.stats();
    let live = stats.live.as_ref();
    LiveTorrentStats {
        info_hash_hex: handle.info_hash().as_string(),
        downloaded_bytes: stats.progress_bytes,
        uploaded_bytes: stats.uploaded_bytes,
        total_bytes: stats.total_bytes,
        progress_percent: if stats.total_bytes == 0 {
            0.0
        } else {
            100.0 * stats.progress_bytes as f64 / stats.total_bytes as f64
        },
        peers: live.map_or(0, |s| s.snapshot.peer_stats.live as usize),
        download_bytes_per_sec: live.map_or(0, |s| s.download_speed.as_bytes()),
        upload_bytes_per_sec: live.map_or(0, |s| s.upload_speed.as_bytes()),
        state: stats.state.to_string(),
    }
}
