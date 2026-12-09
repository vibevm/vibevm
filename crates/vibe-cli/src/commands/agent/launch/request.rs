//! Separate wrapper options from native arguments exactly once.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT");
use super::{prefix_flags::PrefixFlags, worker_prefix};
use anyhow::{Context, Result, ensure};

pub(crate) struct Request {
    pub name: Option<String>,
    pub worktree: Option<String>,
    pub pick: bool,
    pub dry_run: bool,
    pub json: bool,
    pub no_store: bool,
    pub prefix: PrefixFlags,
    pub worker: bool,
    pub native: Vec<String>,
}
impl Request {
    pub(crate) fn parse(argv: Vec<String>, hosted: bool) -> Result<Self> {
        let mut words = argv.into_iter();
        let first = words
            .next()
            .context("missing launcher name; `vibe agent list` names the ones you have")?;
        let pick = first == "--pick-launcher";
        let name = (!pick).then_some(first);
        let mut native = Vec::new();
        let mut worktree = None;
        let (mut dry_run, mut json, mut no_store) = (false, false, false);
        let mut boundary = false;
        while let Some(word) = words.next() {
            match word.as_str() {
                "--" => {
                    boundary = true;
                    break;
                }
                "--worktree" => {
                    ensure!(worktree.is_none(), "duplicate --worktree");
                    worktree = Some(words.next().context("--worktree needs a branch or path")?);
                }
                w if w.starts_with("--worktree=") => {
                    ensure!(worktree.is_none(), "duplicate --worktree");
                    worktree = Some(w[11..].to_owned());
                }
                "--no-store-access" => no_store = true,
                "--dry-run" => dry_run = true,
                _ => native.push(word),
            }
        }
        if dry_run {
            native.retain(|w| {
                if w == "--json" {
                    json = true;
                    false
                } else {
                    true
                }
            });
        }
        let prefix = PrefixFlags::take(&mut native)?;
        let worker = worker_prefix::take(&mut native)?;
        if boundary && !(hosted || worktree.is_some()) {
            native.push("--".into());
        }
        native.extend(words);
        Ok(Self {
            name,
            worktree,
            pick,
            dry_run,
            json,
            no_store,
            prefix,
            worker,
            native,
        })
    }
}
