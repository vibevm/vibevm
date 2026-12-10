//! Translate input to typed RPC operations without looking up environment or paths.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use super::{
    Args,
    args::{Action, Cmd},
    render,
};
use jsonslug::{
    JsonslugError as Error,
    daemon::{self, Operation as Op, Options, Request},
};
use std::path::PathBuf;
fn path(s: &str) -> Result<Vec<String>, Error> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    if trimmed.starts_with('.') {
        jsonslug::parse_path(trimmed)
    } else {
        jsonslug::parse_path(&format!(".{trimmed}"))
    }
}
pub(crate) fn run(args: Args, options: Options, db: PathBuf) -> Result<(), Error> {
    let op = match args.command {
        Cmd::Daemon { action } => match action {
            Action::Serve => return daemon::serve(&options),
            Action::Start => Op::Start,
            Action::Stop => Op::Shutdown,
            Action::Status => Op::Leader,
            Action::Evict => Op::Evict,
        },
        Cmd::Get { path: s } => Op::Get { path: path(&s)? },
        Cmd::Set { path: s, value } => Op::Set {
            path: path(&s)?,
            value: serde_json::from_str(&value)?,
        },
        Cmd::Patch { path: s, value } => Op::Patch {
            path: path(&s)?,
            value: serde_json::from_str(&value)?,
        },
        Cmd::Del { path: s } => Op::Del { path: path(&s)? },
        Cmd::Search {
            collection,
            text,
            limit,
        } => Op::Search {
            collection,
            text,
            limit,
        },
        Cmd::Query { filter } => Op::Query { filter },
        Cmd::Eval { filter, write } => Op::Eval { filter, write },
        Cmd::Import {
            source,
            collection,
            fts,
        } => Op::Import {
            source,
            collection,
            fts,
        },
        Cmd::Flush => Op::Flush,
        Cmd::Status => Op::Status,
    };
    let mut r = Request::new(db, op);
    r.expected = args.expected;
    r.idempotency_key = args.idempotency_key;
    render::output(daemon::execute(&options, &r)?)?;
    Ok(())
}
