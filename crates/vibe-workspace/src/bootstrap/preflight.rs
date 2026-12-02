specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#BOOTSTRAP-MANIFEST");

use std::collections::{HashMap, HashSet, hash_map::Entry};

use anyhow::{Context, Result, bail, ensure};
use vibe_safefs::{ChildKind, FileIdentity, Pinned, Project, identity_key, split_relative};

/// The longest existing prefix stays pinned, even when some parents do not yet exist.
#[derive(Debug)]
pub(super) struct Target {
    #[expect(
        dead_code,
        reason = "retained for exclusive publication after preflight"
    )]
    pub parent: Pinned,
    #[expect(
        dead_code,
        reason = "retained for exclusive publication after preflight"
    )]
    pub absent_parents: Vec<String>,
    #[expect(
        dead_code,
        reason = "retained for exclusive publication after preflight"
    )]
    pub leaf: String,
    pub exists: bool,
}

#[derive(Default)]
pub(super) struct Identities {
    directories: HashMap<FileIdentity, String>,
    leaves: HashSet<FileIdentity>,
}

impl Identities {
    pub(super) fn admit_parent(&mut self, directory: &Pinned, prefix: &str) -> Result<()> {
        match self.directories.entry(directory.identity()?) {
            Entry::Vacant(slot) => {
                slot.insert(prefix.to_owned());
            }
            Entry::Occupied(slot) => ensure!(
                slot.get() == prefix,
                "bootstrap target parent `{prefix}` aliases `{}`",
                slot.get()
            ),
        }
        Ok(())
    }

    pub(super) fn target(
        &mut self,
        project: &Project,
        target: &str,
        apply: bool,
    ) -> Result<Target> {
        let (parents, leaf) = split_relative(target)?;
        let mut parent = project.root_dir()?;
        let mut prefix = String::new();
        self.admit_parent(&parent, &prefix)?;
        for (i, component) in parents.iter().enumerate() {
            match exact_child(project, &parent, component)? {
                None => {
                    return Ok(Target {
                        parent,
                        absent_parents: parents[i..].to_vec(),
                        leaf,
                        exists: false,
                    });
                }
                Some(ChildKind::Directory) => {
                    parent = parent
                        .open_child_checked(component)?
                        .context("bootstrap parent disappeared")?;
                    if !prefix.is_empty() {
                        prefix.push('/');
                    }
                    prefix.push_str(component);
                    self.admit_parent(&parent, &prefix)?;
                }
                Some(_) => bail!("unsafe bootstrap target parent `{component}` in `{target}`"),
            }
        }
        let exists = match exact_child(project, &parent, &leaf)? {
            None => false,
            Some(ChildKind::Regular) => {
                let observed = project
                    .read_source_observation_in(&parent, &leaf)?
                    .with_context(|| format!("bootstrap target disappeared: {target}"))?;
                ensure!(
                    self.leaves.insert(observed.identity()),
                    "bootstrap target `{target}` aliases another file"
                );
                true
            }
            Some(_) if apply => true,
            Some(_) => bail!("unsafe bootstrap target: {target}"),
        };
        Ok(Target {
            parent,
            absent_parents: vec![],
            leaf,
            exists,
        })
    }
}

fn exact_child(project: &Project, parent: &Pinned, component: &str) -> Result<Option<ChildKind>> {
    let key = identity_key(component);
    let mut listed = false;
    for child in project.child_names(parent)? {
        if identity_key(&child) == key {
            ensure!(
                child == component,
                "bootstrap component `{component}` aliases `{child}`"
            );
            listed = true;
        }
    }
    let kind = parent.child_kind(component)?;
    // Also refuse native aliases not covered by the portable key: a lookup
    // must not resolve an entry that was never listed under that exact name.
    ensure!(
        listed == kind.is_some(),
        "bootstrap component `{component}` does not match directory listing"
    );
    Ok(kind)
}
