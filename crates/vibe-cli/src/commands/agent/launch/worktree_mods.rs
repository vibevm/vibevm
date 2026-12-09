//! Worktree options are admitted only in the launcher's contiguous wrapper header.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT");
use anyhow::{Context, Result, bail, ensure};
use std::{iter::Peekable, vec::IntoIter};
use vibe_wt::is_valid_literal_branch_name;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WorktreeTarget {
    Plain,
    CurrentWorktree,
    CreateAuto,
    CreateOrOpenNamed(String),
    Existing(String),
    Picker,
}
impl WorktreeTarget {
    pub(crate) fn label(&self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::CurrentWorktree => "current",
            Self::CreateAuto => "create-auto",
            Self::CreateOrOpenNamed(_) => "create-or-open-named",
            Self::Existing(_) => "existing",
            Self::Picker => "picker",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WorktreeExitStrategy {
    Ask,
    Keep,
    Merge,
    Remove,
}
#[derive(Clone, Debug)]
pub(crate) struct WorktreeMods {
    pub target: WorktreeTarget,
    pub strategy: WorktreeExitStrategy,
    pub explicit_strategy: bool,
    pub force_merge: bool,
    pub force_remove: bool,
}
impl WorktreeMods {
    pub(super) fn new(hosted: bool) -> Self {
        Self {
            target: if hosted {
                WorktreeTarget::CurrentWorktree
            } else {
                WorktreeTarget::Plain
            },
            strategy: WorktreeExitStrategy::Keep,
            explicit_strategy: false,
            force_merge: false,
            force_remove: false,
        }
    }
    fn set_target(&mut self, target: WorktreeTarget) -> Result<()> {
        ensure!(
            matches!(
                self.target,
                WorktreeTarget::Plain | WorktreeTarget::CurrentWorktree
            ),
            "duplicate or conflicting worktree target"
        );
        self.target = target;
        Ok(())
    }
    fn set_strategy(&mut self, value: &str) -> Result<()> {
        use WorktreeExitStrategy::*;
        ensure!(
            !self.explicit_strategy,
            "duplicate or conflicting exit strategy"
        );
        self.strategy = match value {
            "ask" => Ask,
            "keep" => Keep,
            "merge" => Merge,
            "remove" => Remove,
            _ => bail!("--on-exit needs ask, keep, merge or remove"),
        };
        self.explicit_strategy = true;
        Ok(())
    }
    pub(super) fn take(
        &mut self,
        word: &str,
        words: &mut Peekable<IntoIter<String>>,
    ) -> Result<bool> {
        use WorktreeTarget::*;
        match word {
            "+wt" => {
                let target = words
                    .next_if(|s| is_valid_literal_branch_name(s))
                    .map_or(CreateAuto, CreateOrOpenNamed);
                self.set_target(target)?;
            }
            w if w.starts_with("+wt=") => {
                let name = &w[4..];
                ensure!(
                    is_valid_literal_branch_name(name),
                    "invalid literal branch name in +wt={name}"
                );
                self.set_target(CreateOrOpenNamed(name.into()))?;
            }
            "+wtui" => self.set_target(Picker)?,
            "--worktree" => self.set_target(Existing(
                words
                    .next()
                    .filter(|s| !s.is_empty() && s != "--")
                    .context("--worktree needs a branch or path")?,
            ))?,
            w if w.starts_with("--worktree=") => {
                ensure!(w.len() > 11, "--worktree needs a branch or path");
                self.set_target(Existing(w[11..].into()))?;
            }
            "+ask" | "+keep" | "+merge" | "+remove" => self.set_strategy(&word[1..])?,
            "--on-exit" => {
                self.set_strategy(&words.next().context("missing --on-exit strategy")?)?
            }
            w if w.starts_with("--on-exit=") => self.set_strategy(&w[10..])?,
            "+merge/force" | "--force-merge" => {
                ensure!(!self.force_merge, "duplicate force-merge");
                if word.starts_with('+') {
                    self.set_strategy("merge")?;
                }
                self.force_merge = true;
            }
            "+remove/force" | "--force-remove" => {
                ensure!(!self.force_remove, "duplicate force-remove");
                if word.starts_with('+') {
                    self.set_strategy("remove")?;
                }
                self.force_remove = true;
            }
            w if w.starts_with('+') => bail!(
                "unknown modifier {w}; expected +wt[=<name>], +wtui, +ask, +keep, +merge[/force] or +remove[/force]; use -- +... to pass a native argument"
            ),
            _ => return Ok(false),
        }
        Ok(true)
    }
    pub(super) fn finish(&mut self) -> Result<()> {
        use WorktreeExitStrategy::*;
        ensure!(
            !(self.force_merge && self.force_remove),
            "conflicting force flags"
        );
        let forced = if self.force_merge {
            Some(Merge)
        } else if self.force_remove {
            Some(Remove)
        } else {
            None
        };
        if let Some(strategy) = forced {
            ensure!(
                !self.explicit_strategy || self.strategy == strategy,
                "force flag conflicts with exit strategy"
            );
            self.strategy = strategy;
            self.explicit_strategy = true;
        }
        if self.explicit_strategy {
            ensure!(
                self.target != WorktreeTarget::Plain,
                "exit strategy requires a worktree target"
            );
        } else if matches!(
            self.target,
            WorktreeTarget::CreateAuto
                | WorktreeTarget::CreateOrOpenNamed(_)
                | WorktreeTarget::Picker
        ) {
            self.strategy = Ask;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{WorktreeExitStrategy::*, WorktreeTarget::*};
    use crate::commands::agent::launch::Request;
    fn parse(words: &[&str], hosted: bool) -> anyhow::Result<Request> {
        Request::parse(words.iter().map(|s| s.to_string()).collect(), hosted)
    }
    #[test]
    fn uwt_target_and_prompt_boundaries() {
        for (args, target, tail) in [
            (vec!["+wt"], CreateAuto, vec![]),
            (vec!["+wt", "fix"], CreateOrOpenNamed("fix".into()), vec![]),
            (vec!["+wt", "fix bug"], CreateAuto, vec!["fix bug"]),
            (vec!["+wt", "-p", "hi"], CreateAuto, vec!["-p", "hi"]),
            (vec!["+wt", "--", "fix"], CreateAuto, vec!["fix"]),
            (vec!["+wt=feat"], CreateOrOpenNamed("feat".into()), vec![]),
            (vec!["+wtui"], Picker, vec![]),
            (vec!["--", "+mrege"], Plain, vec!["--", "+mrege"]),
            (
                vec!["+wt", "--", "--", "+keep"],
                CreateAuto,
                vec!["--", "+keep"],
            ),
            (vec!["prompt", "+keep"], Plain, vec!["prompt", "+keep"]),
        ] {
            let r = parse(&[&["claude"][..], &args].concat(), false).unwrap();
            assert_eq!(r.mods.target, target);
            assert_eq!(r.native, tail);
            assert_eq!(r.mods.strategy, if target == Plain { Keep } else { Ask });
        }
        assert_eq!(parse(&["claude", "--", "--"], true).unwrap().native, ["--"]);
        assert_eq!(
            parse(&["claude", "--worktree", "a"], true)
                .unwrap()
                .mods
                .strategy,
            Keep
        );
    }
    #[test]
    fn uwt_distinct_force_flags() {
        for (args, strategy, m, r) in [
            (vec!["+merge"], Merge, false, false),
            (vec!["+merge/force"], Merge, true, false),
            (vec!["+remove/force"], Remove, false, true),
            (vec!["--force-remove"], Remove, false, true),
            (
                vec!["--force-merge", "--on-exit", "merge"],
                Merge,
                true,
                false,
            ),
        ] {
            let mods = parse(&[&["claude", "+wt"][..], &args].concat(), false)
                .unwrap()
                .mods;
            assert_eq!(
                (mods.strategy, mods.force_merge, mods.force_remove),
                (strategy, m, r)
            );
            assert!(mods.explicit_strategy);
        }
    }
    #[test]
    fn uwt_conflicts_and_typos() {
        for args in [
            vec!["+wt", "claude"],
            vec!["claude", "+remove"],
            vec!["claude", "+mrege"],
            vec!["claude", "+ask/force"],
            vec!["claude", "+wt="],
            vec!["claude", "+wt=a b"],
            vec!["claude", "+wt", "+wtui"],
            vec!["claude", "--worktree", "a", "+wt"],
            vec!["claude", "+wt", "+merge", "+remove"],
            vec!["claude", "+wt", "--force-remove", "--force-merge"],
            vec!["claude", "+wt", "--on-exit", "merge", "--force-remove"],
        ] {
            assert!(parse(&args, false).is_err(), "{args:?}");
        }
    }
}
