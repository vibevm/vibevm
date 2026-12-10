//! Separate wrapper options from native arguments exactly once.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT");
use super::{
    prefix_flags::PrefixFlags,
    worker_prefix,
    worktree_mods::{WorktreeMods, WorktreeTarget},
};
use anyhow::{Context, Result, ensure};
use std::path::PathBuf;

pub(crate) struct Request {
    pub name: Option<String>,
    pub mods: WorktreeMods,
    pub pick: bool,
    pub dry_run: bool,
    pub json: bool,
    pub no_store: bool,
    pub source_dir: Option<PathBuf>,
    pub vibe_dir: Option<PathBuf>,
    pub prefix: PrefixFlags,
    pub worker: bool,
    pub native: Vec<String>,
}
impl Request {
    pub(crate) fn parse(argv: Vec<String>, hosted: bool) -> Result<Self> {
        let mut words = argv.into_iter().peekable();
        let first = words
            .next()
            .context("missing launcher name; `vibe agent list` names the ones you have")?;
        ensure!(
            !first.starts_with('+'),
            "put the launcher first: vibe agent claude +wt"
        );
        let pick = first == "--pick-launcher";
        let name = (!pick).then_some(first);
        let mut mods = WorktreeMods::new(hosted);
        let (mut dry_run, mut json, mut no_store) = (false, false, false);
        let (mut source_dir, mut vibe_dir) = (None, None);
        let mut header = Vec::new();
        while let Some(word) = words.peek().cloned() {
            if word == "--" {
                break;
            }
            // --json alone is native; only the contiguous Vibe header can pair it with --dry-run.
            if !(word.starts_with('+')
                || matches!(
                    word.split('=').next(),
                    Some(
                        "--worktree"
                            | "--child"
                            | "--no-stash"
                            | "--on-exit"
                            | "--force-merge"
                            | "--force-remove"
                            | "--no-store-access"
                            | "--source-dir"
                            | "--vibe-dir"
                            | "--dry-run"
                            | "--json"
                            | "--worker-prefix"
                            | "--use-prefix"
                            | "--no-prefix"
                            | "--agy-carrier"
                    )
                ))
            {
                break;
            }
            words.next();
            if mods.take(&word, &mut words)? {
                continue;
            }
            if let Some(val) = take_path_flag("--source-dir", &word, &mut words)? {
                source_dir = Some(val);
                continue;
            }
            if let Some(val) = take_path_flag("--vibe-dir", &word, &mut words)? {
                vibe_dir = Some(val);
                continue;
            }
            match word.as_str() {
                "--dry-run" => dry_run = true,
                "--no-store-access" => no_store = true,
                "--agy-carrier" => {
                    header.push(word);
                    header.push(words.next().context("--agy-carrier needs hook or agent")?);
                }
                _ => header.push(word),
            }
        }
        mods.finish()?;
        if dry_run {
            header.retain(|w| {
                if w == "--json" {
                    json = true;
                    false
                } else {
                    true
                }
            });
        }
        let prefix = PrefixFlags::take(&mut header)?;
        let worker = worker_prefix::take(&mut header)?;
        let mut native = header;
        let mut consume_boundary = hosted
            || mods.target != WorktreeTarget::Plain
            || source_dir.is_some()
            || vibe_dir.is_some();
        for word in words {
            if consume_boundary && word == "--" {
                consume_boundary = false;
            } else {
                native.push(word);
            }
        }
        Ok(Self {
            name,
            mods,
            pick,
            dry_run,
            json,
            no_store,
            source_dir,
            vibe_dir,
            prefix,
            worker,
            native,
        })
    }
}

fn take_path_flag(
    flag: &str,
    word: &str,
    words: &mut std::iter::Peekable<std::vec::IntoIter<String>>,
) -> Result<Option<PathBuf>> {
    if word == flag {
        let value = words
            .next()
            .with_context(|| format!("{flag} requires a directory path"))?;
        ensure!(!value.trim().is_empty(), "{flag} path cannot be empty");
        return Ok(Some(PathBuf::from(value)));
    }
    if let Some(rest) = word
        .strip_prefix(flag)
        .and_then(|tail| tail.strip_prefix('='))
    {
        ensure!(!rest.trim().is_empty(), "{flag} path cannot be empty");
        return Ok(Some(PathBuf::from(rest)));
    }
    Ok(None)
}
