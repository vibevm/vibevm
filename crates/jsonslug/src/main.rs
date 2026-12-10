//! Process composition root. Resolve ambient settings only here; version and worker bypass discovery.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
mod cli;
use clap::Parser;
use jsonslug::{
    JsonslugError as Error,
    daemon::{Mode, Options},
};
use std::{env, path::PathBuf, time::Duration};
fn path(key: &str) -> Option<PathBuf> {
    env::var_os(key)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}
fn run() -> Result<(), Error> {
    if env::args_os().nth(1).is_some_and(|s| s == "__eval-worker") {
        return jsonslug::run_eval_worker_stdio();
    }
    let a = cli::Args::parse();
    let data = if cfg!(windows) {
        path("LOCALAPPDATA")
    } else {
        path("XDG_DATA_HOME").or_else(|| path("HOME").map(|p| p.join(".local/share")))
    }
    .map(|p| p.join("jsonslug"));
    let runtime = a
        .runtime_dir
        .clone()
        .or_else(|| path("JSONSLUG_RUNTIME_DIR"))
        .or_else(|| path("XDG_RUNTIME_DIR").map(|p| p.join("jsonslug")))
        .or_else(|| data.as_ref().map(|p| p.join("run")))
        .ok_or(Error::Invalid("specify --runtime-dir"))?;
    let db =
        a.db.clone()
            .or_else(|| data.map(|p| p.join("document.db")))
            .unwrap_or_else(|| runtime.join("document.db"));
    let mut o = Options::new(runtime, env::current_exe()?);
    o.mode = if a.direct {
        Mode::Direct
    } else {
        match env::var_os("JSONSLUG_MODE")
            .as_deref()
            .and_then(|v| v.to_str())
        {
            None | Some("auto") => Mode::Auto,
            Some("direct") => Mode::Direct,
            Some("daemon") => Mode::Daemon,
            _ => return Err(Error::Invalid("unknown JSONSLUG_MODE")),
        }
    };
    o.idle_exit = a.idle_exit_secs.map(Duration::from_secs);
    if let Some(paths) = env::var_os("PATH") {
        o.search_path = env::split_paths(&paths).collect()
    }
    cli::run(a, o, db)
}
fn main() {
    if let Err(e) = run() {
        eprintln!("jsonslug: {e}");
        std::process::exit(if matches!(e, Error::Unavailable) {
            77
        } else {
            1
        })
    }
}
