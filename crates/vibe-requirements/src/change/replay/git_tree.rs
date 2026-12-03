//! A replay snapshot holds names and modes, not a copy of every blob.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-MECHANICS");

use super::ReplayError;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::{Command, Output},
};

/// One leaf of a Git tree. Its OID and mode are taken from the same tree listing.
#[derive(Debug, PartialEq, Eq)]
pub struct GitBlob {
    oid: String,
    mode: String,
}

impl GitBlob {
    /// Full hexadecimal Git object name.
    pub fn oid(&self) -> &str {
        &self.oid
    }
    /// Six-digit Git mode (ordinary file, executable, symbolic link or gitlink).
    pub fn mode(&self) -> &str {
        &self.mode
    }
    /// The Git object type recorded by this mode.
    pub fn object_type(&self) -> &'static str {
        if self.mode == "160000" {
            "commit"
        } else {
            "blob"
        }
    }
}

/// A repository listing pinned to a single resolved commit.
#[derive(Debug)]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-MECHANICS")]
pub struct GitTree {
    root: PathBuf,
    display_ref: String,
    oid: String,
    files: BTreeMap<String, GitBlob>,
    // Include directories: A/x and a/y collide even without a shared leaf name.
    // None marks more than one spelling of a portable lookup key.
    spellings: BTreeMap<String, Option<String>>,
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-READS-ONLY")]
fn git(root: &Path, args: &[&str]) -> std::io::Result<Output> {
    Command::new("git")
        .current_dir(root)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .args(args)
        .output()
}

fn full_oid(s: &str) -> bool {
    matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn parse_oid(stdout: &[u8]) -> Option<String> {
    let line = std::str::from_utf8(stdout)
        .ok()?
        .trim_end_matches(['\r', '\n']);
    full_oid(line).then(|| line.to_owned())
}

fn invalid(path: &str) -> ReplayError {
    ReplayError::InvalidTree(path.to_owned())
}

fn portable(component: &str) -> bool {
    let device = component
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    !component.is_empty()
        && !component.ends_with(['.', ' '])
        && !component.eq_ignore_ascii_case(".git")
        && !component.contains(|c: char| c.is_control() || r#"<>:"\|?*"#.contains(c))
        && !matches!(
            device.as_str(),
            "AUX" | "CON" | "NUL" | "PRN" | "CONIN$" | "CONOUT$"
        )
        && !["COM", "LPT"].iter().any(|prefix| {
            device.strip_prefix(prefix).is_some_and(|s| {
                matches!(
                    s,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        })
}

// Model the spellings that can alias on a case-insensitive filesystem, without
// using the host filesystem or normalising the path we return to callers.
fn lookup_key(path: &str) -> String {
    path.split(['/', '\\'])
        .map(|s| s.trim_end_matches(['.', ' ']).to_lowercase())
        .collect::<Vec<_>>()
        .join("/")
}

fn prefixes(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('/')
        .map(move |(i, _)| &path[..i])
        .chain(std::iter::once(path))
}

impl GitTree {
    /// Resolve `reference` once in `root`, then enumerate the resulting commit by OID.
    pub fn freeze(root: &Path, reference: &str) -> Result<Self, ReplayError> {
        let root = root.canonicalize().map_err(|_| invalid("."))?;
        let oid = Self::resolve_commit(&root, reference)?;
        Self::at_commit(&root, reference, &oid)
    }

    pub(crate) fn resolve_commit(root: &Path, reference: &str) -> Result<String, ReplayError> {
        let resolved = git(
            root,
            &[
                "rev-parse",
                "--verify",
                "--end-of-options",
                &format!("{reference}^{{commit}}"),
            ],
        )
        .map_err(|_| invalid("."))?;
        if !resolved.status.success() || reference.is_empty() {
            return Err(ReplayError::MissingRef(reference.into()));
        }
        parse_oid(&resolved.stdout).ok_or_else(|| invalid("."))
    }

    pub(crate) fn merge_base(root: &Path, head: &str, target: &str) -> Option<String> {
        if !full_oid(head)
            || !full_oid(target)
            || Self::resolve_commit(root, target).ok()? != target
        {
            return None;
        }
        let result = git(root, &["merge-base", head, target]).ok()?;
        result.status.success().then(|| parse_oid(&result.stdout))?
    }

    pub(crate) fn path_history(root: &Path, head: &str, paths: &[String]) -> Option<Vec<String>> {
        if !full_oid(head) || paths.is_empty() {
            return None;
        }
        let mut args = vec![
            "--literal-pathspecs",
            "log",
            "-n",
            "50",
            "--format=%H",
            head,
            "--",
        ];
        args.extend(paths.iter().map(String::as_str));
        let result = git(root, &args).ok()?;
        if !result.status.success() {
            return None;
        }
        std::str::from_utf8(&result.stdout)
            .ok()?
            .lines()
            .map(|line| full_oid(line).then(|| line.to_owned()))
            .collect()
    }

    pub(crate) fn at_commit(root: &Path, reference: &str, oid: &str) -> Result<Self, ReplayError> {
        if !full_oid(oid) {
            return Err(invalid("."));
        }
        let listing =
            git(root, &["ls-tree", "-r", "-z", "--full-tree", oid]).map_err(|_| invalid("."))?;
        if !listing.status.success() {
            return Err(invalid("."));
        }
        let mut tree = Self {
            root: root.into(),
            display_ref: reference.into(),
            oid: oid.into(),
            files: BTreeMap::new(),
            spellings: BTreeMap::new(),
        };
        tree.parse_listing(&listing.stdout)?;
        Ok(tree)
    }

    fn parse_listing(&mut self, mut listing: &[u8]) -> Result<(), ReplayError> {
        while !listing.is_empty() {
            let end = listing
                .iter()
                .position(|&b| b == 0)
                .ok_or_else(|| invalid("."))?;
            let record = &listing[..end];
            listing = &listing[end + 1..];
            let tab = record
                .iter()
                .position(|&b| b == b'\t')
                .ok_or_else(|| invalid("."))?;
            let raw = &record[tab + 1..];
            // Escape invalid bytes inside their component. A control character keeps it
            // nonportable; a valid sibling is still available for an unrelated lookup.
            let path = raw
                .split(|&b| b == b'/')
                .map(|c| match std::str::from_utf8(c) {
                    Ok(s) if !s.starts_with('\x01') => s.to_owned(),
                    _ => format!("\x01{c:x?}"),
                })
                .collect::<Vec<_>>()
                .join("/");
            let header = std::str::from_utf8(&record[..tab]).map_err(|_| invalid(&path))?;
            let mut fields = header.split(' ');
            let (Some(mode), Some(kind), Some(oid), None) =
                (fields.next(), fields.next(), fields.next(), fields.next())
            else {
                return Err(invalid(&path));
            };
            if !matches!(
                (mode, kind),
                ("100644" | "100755" | "120000", "blob") | ("160000", "commit")
            ) || !full_oid(oid)
                || oid.len() != self.oid.len()
                || path.split('/').any(str::is_empty)
            {
                return Err(invalid(&path));
            }
            // Also index apparent directories in backslash names. E.g. a tree
            // containing `src\\x` must not report the `src` subtree as absent.
            for (i, _) in path.match_indices('\\') {
                self.spellings.insert(lookup_key(&path[..i]), None);
            }
            for name in prefixes(&path) {
                self.spellings
                    .entry(lookup_key(name))
                    .and_modify(|previous| {
                        if previous.as_deref() != Some(name) {
                            *previous = None;
                        }
                    })
                    .or_insert_with(|| Some(name.to_owned()));
            }
            let blob = GitBlob {
                mode: mode.into(),
                oid: oid.into(),
            };
            if self.files.insert(path.clone(), blob).is_some() {
                return Err(invalid(&path));
            }
        }
        Ok(())
    }

    /// Original spelling of the target; never used for subsequent Git lookups.
    pub fn display_ref(&self) -> &str {
        &self.display_ref
    }
    /// Full OID of the commit selected at resolution.
    pub fn oid(&self) -> &str {
        &self.oid
    }

    fn validate_spelling(&self, path: &str) -> Result<(), ReplayError> {
        if !path.split('/').all(portable) {
            return Err(invalid(path));
        }
        for name in prefixes(path) {
            if let Some(spelling) = self.spellings.get(&lookup_key(name))
                && spelling.as_deref() != Some(name)
            {
                return Err(invalid(name));
            }
        }
        Ok(())
    }

    // Historical search ignores non-regular forms, but a spelling collision
    // makes the revision ambiguous even when another candidate is regular.
    pub(crate) fn historical_entry(&self, path: &str) -> Result<Option<&GitBlob>, ReplayError> {
        self.validate_spelling(path)?;
        Ok(self
            .files
            .get(path)
            .filter(|b| matches!(b.mode(), "100644" | "100755")))
    }

    fn validate(&self, path: &str, directory: bool) -> Result<(), ReplayError> {
        self.validate_spelling(path)?;
        for name in prefixes(path) {
            if let Some(blob) = self.files.get(name)
                && (directory || name != path || !matches!(blob.mode(), "100644" | "100755"))
            {
                return Err(invalid(name));
            }
        }
        Ok(())
    }

    /// Query one regular file without reading its contents. Refuse non-file mappings.
    pub fn entry(&self, repo_path: &str) -> Result<Option<&GitBlob>, ReplayError> {
        self.validate(repo_path, false)?;
        let entry = self.files.get(repo_path);
        if entry.is_none() && self.spellings.contains_key(&lookup_key(repo_path)) {
            return Err(invalid(repo_path));
        }
        Ok(entry)
    }

    /// List regular files beneath a directory in repository-relative path order.
    /// An empty prefix selects the root. Reject invalid mappings before yielding entries.
    pub fn entries_under(
        &self,
        repo_prefix: &str,
    ) -> Result<impl Iterator<Item = (&str, &GitBlob)>, ReplayError> {
        let prefix = if repo_prefix.is_empty() {
            String::new()
        } else {
            self.validate(repo_prefix, true)?;
            format!("{repo_prefix}/")
        };
        let entries = self
            .files
            .range(prefix.clone()..)
            .take_while(move |(path, _)| path.starts_with(&prefix));
        for (path, _) in entries.clone() {
            self.validate(path, false)?;
        }
        Ok(entries.map(|(path, blob)| (path.as_str(), blob)))
    }

    /// Read the exact blob by OID, never from the index, checkout, or display ref.
    pub fn bytes(&self, path: &str) -> Result<Option<Vec<u8>>, ReplayError> {
        let Some(blob) = self.entry(path)? else {
            return Ok(None);
        };
        let output =
            git(&self.root, &["cat-file", "blob", blob.oid()]).map_err(|_| invalid(path))?;
        if !output.status.success() {
            return Err(invalid(path));
        }
        Ok(Some(output.stdout))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-MECHANICS")]
    fn requested_tree_mappings_are_unambiguous_regular_files() {
        let oid = "e".repeat(40);
        let mut tree = GitTree {
            root: PathBuf::new(),
            display_ref: String::new(),
            oid: oid.clone(),
            files: BTreeMap::new(),
            spellings: BTreeMap::new(),
        };
        for (header, path) in [
            ("100755 blob", "ok/bin"),
            ("100644 blob", "A/x"),
            ("100644 blob", "a/y"),
            ("120000 blob", "link"),
            ("160000 commit", "submodule"),
            ("100644 blob", "prefix\\bad"),
            ("100644 blob", "bad/name."),
        ] {
            tree.parse_listing(format!("{header} {oid}\t{path}\0").as_bytes())
                .unwrap();
        }
        assert_eq!(tree.entry("ok/bin").unwrap().unwrap().mode(), "100755");
        for path in ["link", "link/file", "submodule", "submodule/file", "ok"] {
            assert_eq!(tree.historical_entry(path).unwrap(), None, "{path}");
        }
        assert!(tree.historical_entry("a/y").is_err());
        for path in [
            "A/x",
            "a/new",
            "link",
            "link/file",
            "submodule",
            "submodule/file",
            "bad/name",
            "C:/a",
            "../a",
            "CON",
            "ok//bin",
        ] {
            assert!(
                matches!(tree.bytes(path), Err(ReplayError::InvalidTree(_))),
                "{path}"
            );
        }
        for prefix in ["A", "link", "submodule", "prefix", "bad"] {
            assert!(tree.entries_under(prefix).is_err(), "{prefix}");
        }
        for record in [
            format!("120000 commit {oid}\twrong\0"),
            "100644 blob ee\tshort\0".into(),
            format!("100644 blob {oid}\tunterminated"),
        ] {
            assert!(tree.parse_listing(record.as_bytes()).is_err());
        }
    }
}
