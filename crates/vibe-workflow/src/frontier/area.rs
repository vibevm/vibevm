//! Source-byte observations, independent of status labels, HEAD blobs and timestamps.
use crate::error::{WorkflowErrorCode::UnsafePath, WorkflowRefusal};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use specmark::spec;
use std::{collections::BTreeMap, path::Path, process::Command};
use vibe_safefs::{ChildKind, FileIdentity, Project, identity_key, split_relative};

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER");
type Result<T> = std::result::Result<T, WorkflowRefusal>;
fn safe<T, E>(value: std::result::Result<T, E>) -> Result<T> {
    value.map_err(|_| UnsafePath.into())
}
fn require(ok: bool) -> Result<()> {
    if ok { Ok(()) } else { Err(UnsafePath.into()) }
}
fn validate(path: &str) -> Result<()> {
    safe(split_relative(path))?;
    require(path.split('/').all(|c| identity_key(c) != ".git"))
}

/// The portable issue/ACK inventory contains neither source bytes nor link targets.
/// ```
/// use vibe_workflow::frontier::area::SourceSnapshot;
/// assert!(serde_json::from_str::<SourceSnapshot>("{}").is_err());
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SourceSnapshot {
    consumer: String,
    session_id: String,
    store: Option<String>,
    files: BTreeMap<String, Leaf>,
}
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Leaf {
    File([u8; 32]),
    Link([u8; 32]),
}

// The caller supplies the locator's actual placement, never a user-defined ignore list.
struct Exclusions<'a> {
    control: [String; 3],
    store: Option<&'a str>,
}
impl Exclusions<'_> {
    fn contains(&self, path: &str) -> bool {
        self.control.iter().any(|c| c == path)
            || self.store.is_some_and(|s| Path::new(path).starts_with(s))
    }
}
impl SourceSnapshot {
    /// Capture the selected consumer. `store` is its selected session directory relative to this
    /// root, or `None` for a store outside the consumer. No Git index or source file is written.
    /// ```no_run
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// use vibe_workflow::{frontier::area::SourceSnapshot, state::session_id};
    /// let root = vibe_safefs::Project::open(&std::env::current_dir()?)?;
    /// let issue = SourceSnapshot::capture(&root, &session_id("demo")?, None)?;
    /// # Ok(()) }
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER")]
    pub fn capture(project: &Project, session_id: &str, store: Option<&str>) -> Result<Self> {
        require(session_id.strip_prefix("wf-").is_some_and(|h| {
            h.len() == 64
                && h.bytes()
                    .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        }))?;
        if let Some(s) = store {
            validate(s)?;
            require(s.rsplit('/').next() == Some(session_id))?;
        }
        let local = format!(".vibe/workflow-local/{session_id}");
        let exclude = Exclusions {
            control: [
                format!("{local}/locator.json"),
                format!("{local}/intent.json"),
                format!(".vibe/workflow-{session_id}.lock"),
            ],
            store,
        };
        check_root(project)?;
        require(git(project, &["rev-parse", "--is-inside-work-tree"])? == b"true\n")?;
        let first = observe(project, &exclude)?;
        require(first == observe(project, &exclude)?)?;
        check_root(project)?;
        Ok(Self {
            consumer: safe(project.identity_token())?,
            session_id: session_id.into(),
            store: store.map(str::to_owned),
            files: first.files,
        })
    }

    /// Compare the union of both inventories against exact component prefixes. A rename may
    /// violate the area at either or both names. A refusal never touches either name.
    /// ```
    /// use vibe_workflow::frontier::area::SourceSnapshot;
    /// fn unchanged(issue: &SourceSnapshot, ack: &SourceSnapshot) -> bool {
    ///     issue.check_write_area(ack, &[]).is_ok()
    /// }
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER")]
    pub fn check_write_area(&self, ack: &Self, write_area: &[String]) -> Result<()> {
        require(
            self.consumer == ack.consumer
                && self.session_id == ack.session_id
                && self.store == ack.store,
        )?;
        for area in write_area {
            validate(area)?;
        }
        let mut outside = Vec::new();
        for name in self
            .files
            .keys()
            .chain(ack.files.keys().filter(|n| !self.files.contains_key(*n)))
        {
            validate(name)?;
            if self.files.get(name) != ack.files.get(name)
                && !write_area.iter().any(|a| Path::new(name).starts_with(a))
            {
                outside.push(name.clone());
            }
        }
        if outside.is_empty() {
            Ok(())
        } else {
            Err(WorkflowRefusal::outside_write_area(outside)?)
        }
    }
}

fn check_root(project: &Project) -> Result<()> {
    let named = safe(Project::open(project.root_path()))?;
    require(safe(named.root_identity())? == safe(project.root_identity())?)
}
fn git(project: &Project, args: &[&str]) -> Result<Vec<u8>> {
    let mut cmd = Command::new("git");
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("GIT_") {
            cmd.env_remove(key);
        }
    }
    let out = safe(
        cmd.current_dir(project.root_path())
            .env("GIT_OPTIONAL_LOCKS", "0")
            .args([
                "-c",
                "core.fsmonitor=false",
                "-c",
                "core.untrackedCache=false",
            ])
            .args(args)
            .output(),
    )?;
    require(out.status.success())?;
    Ok(out.stdout)
}
#[derive(Default, Eq, PartialEq)]
struct Pass {
    files: BTreeMap<String, Leaf>,
    dirs: BTreeMap<String, FileIdentity>,
}
fn observe(project: &Project, exclude: &Exclusions<'_>) -> Result<Pass> {
    let mut pass = Pass::default();
    // --stage supplies index modes only to distinguish gitlinks. Never use index blob IDs as
    // evidence of working bytes. The pathspec scopes both queries to the selected subproject.
    for tracked in [true, false] {
        let flag = if tracked { "--stage" } else { "--others" };
        let bytes = git(
            project,
            &["ls-files", "-z", flag, "--exclude-standard", "--", "."],
        )?;
        let rows = safe(std::str::from_utf8(&bytes))?;
        require(rows.is_empty() || rows.ends_with('\0'))?;
        for row in rows.split_terminator('\0') {
            let (header, name) = if tracked {
                row.split_once('\t').ok_or(UnsafePath)?
            } else {
                ("", row)
            };
            validate(name)?;
            if exclude.contains(name) {
                continue;
            }
            // A nested repository is not a file. Refuse rather than certify its unobserved contents.
            require(!header.starts_with("160000 "))?;
            if let Some(leaf) = read_leaf(project, name, &mut pass.dirs)? {
                if let Some(old) = pass.files.insert(name.into(), leaf.clone()) {
                    require(old == leaf)?;
                }
            } else {
                require(tracked)?;
            }
        }
    }
    Ok(pass)
}

fn read_leaf(
    project: &Project,
    path: &str,
    dirs: &mut BTreeMap<String, FileIdentity>,
) -> Result<Option<Leaf>> {
    let mut parent = safe(project.root_dir())?;
    let mut parts = path.split('/').peekable();
    let mut prefix = String::new();
    while let Some(name) = parts.next() {
        let kind = safe(parent.child_kind(name))?;
        if parts.peek().is_none() {
            return match kind {
                None | Some(ChildKind::Directory) => Ok(None),
                Some(ChildKind::Regular) => {
                    let source = safe(project.read_source_observation_in(&parent, name))?
                        .ok_or(UnsafePath)?;
                    Ok(Some(Leaf::File(Sha256::digest(source.bytes()).into())))
                }
                Some(ChildKind::Link) => {
                    let text = safe(parent.read_link_child(name))?;
                    Ok(Some(Leaf::Link(
                        Sha256::digest(text.as_os_str().as_encoded_bytes()).into(),
                    )))
                }
                Some(ChildKind::Special) => Err(UnsafePath.into()),
            };
        }
        // A tracked descendant can disappear because a file or link replaced its parent.
        // Its replacement is inventoried at its own name; never descend through that link.
        if kind != Some(ChildKind::Directory) {
            return Ok(None);
        }
        parent = safe(parent.open_child(name))?;
        prefix.push_str(name);
        prefix.push('/');
        let id = safe(parent.identity())?;
        if let Some(old) = dirs.insert(prefix.clone(), id) {
            require(old == id)?;
        }
    }
    Err(UnsafePath.into())
}
