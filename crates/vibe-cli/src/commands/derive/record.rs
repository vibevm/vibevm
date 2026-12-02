specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#cli-surface");

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, path::Path};

pub(crate) const RECORD_FILENAME: &str = "vibe-derive.toml";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DeriveRecords {
    pub(crate) schema: u32,
    #[serde(default, rename = "copy", skip_serializing_if = "Vec::is_empty")]
    pub(crate) copies: Vec<DeriveRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DeriveRecord {
    pub(crate) name: String,
    pub(crate) package: String,
    pub(crate) version: String,
    pub(crate) path: String,
    pub(crate) to: String,
    #[serde(rename = "file")]
    pub(crate) files: Vec<DeriveFileRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DeriveFileRow {
    pub(crate) path: String,
    pub(crate) sha256: String,
}

pub(crate) fn portable_relative(value: &str) -> Result<(), String> {
    if value.contains(['\\', ':']) || value.split('/').any(|p| matches!(p, "" | "." | "..")) {
        return Err(format!(
            "`{value}` must be a relative path with forward slashes and no `.` or `..` components"
        ));
    }
    Ok(())
}

pub(super) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

impl DeriveRecords {
    pub(crate) fn find(&self, name: &str) -> Result<&DeriveRecord> {
        self.copies
            .iter()
            .find(|copy| copy.name == name)
            .with_context(|| format!("no derived copy named `{name}`; run `vibe derive list`"))
    }

    pub(crate) fn read(root: &Path) -> Result<Self> {
        let Some(bytes) = vibe_safefs::Project::open(root)?.read_source_bytes(RECORD_FILENAME)?
        else {
            return Ok(Self {
                schema: 1,
                copies: Vec::new(),
            });
        };
        let text = std::str::from_utf8(&bytes).context("`vibe-derive.toml` is not valid")?;
        let records: Self = toml::from_str(text).context("`vibe-derive.toml` is not valid")?;
        records.validate().map_err(anyhow::Error::msg)?;
        Ok(records)
    }

    pub(crate) fn write(&mut self, root: &Path) -> Result<()> {
        self.copies.sort_by(|a, b| a.name.cmp(&b.name));
        for copy in &mut self.copies {
            copy.files.sort_by(|a, b| a.path.cmp(&b.path));
        }
        self.validate().map_err(anyhow::Error::msg)?;
        let text = toml::to_string_pretty(self)?;
        vibe_safefs::Project::open(root)?
            .write_atomic(RECORD_FILENAME, text.as_bytes())
            .map_err(vibe_safefs::PublishError::into_report)?;
        Ok(())
    }

    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.schema != 1 {
            return Err(format!("{RECORD_FILENAME}: schema must be 1"));
        }
        let deps = vibe_core::layout::current_vibedeps_root();
        let mut names = BTreeSet::new();
        for (i, copy) in self.copies.iter().enumerate() {
            let name = &copy.name;
            if !valid_name(name) || !names.insert(name) {
                return Err(format!(
                    "{RECORD_FILENAME}: invalid or duplicate name `{name}`"
                ));
            }
            let invalid = |msg: String| format!("{RECORD_FILENAME}: copy `{name}`: {msg}");
            if !copy
                .package
                .split_once('/')
                .is_some_and(|(g, n)| !g.is_empty() && !n.is_empty() && !n.contains('/'))
            {
                return Err(invalid(format!("invalid package `{}`", copy.package)));
            }
            semver::Version::parse(&copy.version)
                .map_err(|e| invalid(format!("invalid version: {e}")))?;
            portable_relative(&copy.path).map_err(&invalid)?;
            portable_relative(&copy.to).map_err(&invalid)?;
            let to = Path::new(&copy.to);
            if to.starts_with(".git") || to.starts_with(".vibe") || to.starts_with(&deps) {
                return Err(invalid(format!(
                    "`{}` is inside a directory vibe manages",
                    copy.to
                )));
            }
            if to.starts_with(RECORD_FILENAME) {
                return Err(invalid(format!(
                    "`{}` conflicts with the derive record",
                    copy.to
                )));
            }
            for previous in &self.copies[..i] {
                let other = Path::new(&previous.to);
                if other.starts_with(to) || to.starts_with(other) {
                    return Err(format!(
                        "{RECORD_FILENAME}: copies `{}` and `{name}` overlap",
                        previous.name
                    ));
                }
            }
            if copy.files.is_empty() {
                return Err(invalid("no files".into()));
            }
            let mut paths = BTreeSet::new();
            for file in &copy.files {
                portable_relative(&file.path).map_err(&invalid)?;
                if !paths.insert(&file.path) {
                    return Err(invalid(format!("duplicate file `{}`", file.path)));
                }
                if file.sha256.len() != 64
                    || !file
                        .sha256
                        .bytes()
                        .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
                {
                    return Err(invalid(format!("invalid sha256 for `{}`", file.path)));
                }
            }
        }
        Ok(())
    }
}
