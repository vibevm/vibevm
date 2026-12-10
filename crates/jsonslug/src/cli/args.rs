//! Explicit CLI inputs; ambient defaults are supplied by main.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use clap::{Parser, Subcommand};
use std::path::PathBuf;
#[derive(Parser)]
#[command(name = "jsonslug", version)]
pub(crate) struct Args {
    #[arg(long, global = true)]
    pub db: Option<PathBuf>,
    #[arg(long, global = true)]
    pub runtime_dir: Option<PathBuf>,
    #[arg(long, global = true)]
    pub direct: bool,
    #[arg(long, global = true)]
    pub expected: Option<u64>,
    #[arg(long, global = true)]
    pub idempotency_key: Option<String>,
    #[arg(long, global = true)]
    pub idle_exit_secs: Option<u64>,
    #[command(subcommand)]
    pub command: Cmd,
}
#[derive(Subcommand)]
pub(crate) enum Cmd {
    Get {
        #[arg(default_value = ".")]
        path: String,
    },
    Set {
        path: String,
        value: String,
    },
    Patch {
        path: String,
        value: String,
    },
    Del {
        path: String,
    },
    Query {
        filter: String,
    },
    Eval {
        filter: String,
        #[arg(long)]
        write: bool,
    },
    Search {
        collection: String,
        text: String,
        #[arg(long, default_value_t = 100)]
        limit: u32,
    },
    Flush,
    Import {
        source: PathBuf,
        #[arg(long)]
        collection: Option<String>,
        #[arg(long)]
        fts: Vec<String>,
    },
    Status,
    Daemon {
        #[command(subcommand)]
        action: Action,
    },
}
#[derive(Subcommand)]
pub(crate) enum Action {
    Start,
    Stop,
    Status,
    Evict,
    Serve,
}
