//! Separate wrapper options from native arguments exactly once.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT");
use super::{
    prefix_flags::PrefixFlags,
    worker_prefix,
    worktree_mods::{WorktreeMods, WorktreeTarget},
};
use anyhow::{Context, Result, ensure};

pub(crate) struct Request {
    pub name: Option<String>,
    pub mods: WorktreeMods,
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
        let mut consume_boundary = hosted || mods.target != WorktreeTarget::Plain;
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
            prefix,
            worker,
            native,
        })
    }
}
