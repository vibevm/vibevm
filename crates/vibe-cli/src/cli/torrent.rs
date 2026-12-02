//! Local BitTorrent catalog and foreground seeder commands.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ROUTE");
use clap::{Args, Subcommand};
use std::path::PathBuf;

#[derive(Debug, Args)]
pub struct TorrentArgs {
    #[command(subcommand)]
    pub command: TorrentSubcommand,
}

#[derive(Debug, Subcommand)]
pub enum TorrentSubcommand {
    /// Show local settings, catalog totals and seeder process status.
    Status,
    /// List locally registered torrents without network access.
    List,
    /// Seed registered payloads until interrupted or the global stop file appears.
    Seed(TorrentSeedArgs),
    /// Pause a local torrent catalog entry.
    Pause { infohash: String },
    /// Resume a local torrent catalog entry.
    Resume { infohash: String },
    /// Remove a catalog entry, optionally deleting its managed local data.
    Remove {
        infohash: String,
        #[arg(long)]
        delete_data: bool,
    },
    /// Show settings or atomically apply the supplied changes.
    Settings(TorrentSettingsArgs),
}

#[derive(Debug, Args, Default)]
pub struct TorrentSeedArgs {
    #[arg(long)]
    pub infohash: Option<String>,
    #[arg(long)]
    pub port: Option<u16>,
    #[arg(long)]
    pub no_dht: bool,
    /// Restrict peers and trackers to loopback; disable DHT and UPnP.
    #[arg(long)]
    pub loopback_only: bool,
    /// Publish readiness to a new file in an existing safe directory.
    #[arg(long)]
    pub ready_file: Option<PathBuf>,
}

#[derive(Debug, Args, Default)]
pub struct TorrentSettingsArgs {
    #[arg(long, action = clap::ArgAction::Set)]
    pub dht: Option<bool>,
    #[arg(long, action = clap::ArgAction::Set)]
    pub utp: Option<bool>,
    #[arg(long, action = clap::ArgAction::Set)]
    pub upnp: Option<bool>,
    #[arg(long, conflicts_with = "auto_port")]
    pub port: Option<u16>,
    #[arg(long)]
    pub auto_port: bool,
    #[arg(long)]
    pub add_tracker: Vec<String>,
    #[arg(long)]
    pub remove_tracker: Vec<String>,
    #[arg(long)]
    pub clear_trackers: bool,
    #[arg(long, action = clap::ArgAction::Set)]
    pub keep_seeding: Option<bool>,
    #[arg(long)]
    pub timeout: Option<u64>,
}

impl TorrentSettingsArgs {
    pub(crate) fn mutates(&self) -> bool {
        self.dht.is_some()
            || self.utp.is_some()
            || self.upnp.is_some()
            || self.port.is_some()
            || self.auto_port
            || !self.add_tracker.is_empty()
            || !self.remove_tracker.is_empty()
            || self.clear_trackers
            || self.keep_seeding.is_some()
            || self.timeout.is_some()
    }
}
