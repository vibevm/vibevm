specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-CHECK");

use super::super::target::{SpecTarget, admit};
use super::{CommentLocation, FileRow, refusal};
use anyhow::{Context as _, Result, ensure};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::Path,
};
use vibe_dialect::Diagnostic;
use vibe_requirements::change::DocumentForm;
use vibe_safefs::{Pinned, SourceObservation, path_identity_key};

struct HeldInput {
    target: SpecTarget,
    parent: Pinned,
    name: String,
}

impl HeldInput {
    fn open(target: SpecTarget) -> Result<Self> {
        let (name, dirs) = target.components.split_last().context("missing filename")?;
        let name = name.clone();
        let dirs: Vec<_> = dirs.iter().map(String::as_str).collect();
        let parent = target.project.dir(&dirs, false)?;
        Ok(Self {
            target,
            parent,
            name,
        })
    }

    fn observe(&self) -> Result<SourceObservation> {
        self.target.recheck_root()?;
        self.target
            .project
            .read_source_observation_in(&self.parent, &self.name)?
            .context("source disappeared")
    }
}

pub(super) struct Input {
    held: HeldInput,
    source: Option<SourceObservation>,
    formatted: Option<(String, Vec<usize>)>,
}

impl Input {
    fn format(&self) -> Result<(String, Vec<usize>)> {
        ensure!(
            self.held.target.form == DocumentForm::Xml,
            "expected an XML spec"
        );
        let source = self.source.as_ref().context("missing source observation")?;
        Ok(vibe_specdoc::xml_format_observation(std::str::from_utf8(
            source.bytes(),
        )?)?)
    }

    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-COMMENT-LOSS"
    )]
    pub(super) fn row(&self) -> FileRow {
        let path = &self.held.target.relative;
        let evaluated = self.source.as_ref().zip(self.formatted.as_ref());
        FileRow {
            path: path.clone(),
            canonical: evaluated.map(|(source, (output, _))| source.bytes() == output.as_bytes()),
            written: false,
            comments: self
                .formatted
                .iter()
                .flat_map(|(_, lines)| lines.iter())
                .map(|&line| CommentLocation {
                    file: path.clone(),
                    line,
                })
                .collect(),
        }
    }
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-CHECK")]
pub(super) fn batch(
    project: &Path,
    mut paths: Vec<String>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<Input> {
    paths.sort();
    let mut keys = BTreeMap::new();
    for path in &paths {
        let key = path_identity_key(path);
        if let Some(first) = keys.get(&key) {
            diagnostics.push(refusal(path, format!("duplicate path of {first}")));
        } else {
            keys.insert(key, path);
        }
    }
    for (key, path) in &keys {
        for (i, _) in key.match_indices('/') {
            if let Some(ancestor) = keys.get(&key[..i]) {
                diagnostics.push(refusal(path, format!("ancestor conflict with {ancestor}")));
            }
        }
    }
    let mut inputs = Vec::new();
    let mut admitted = HashSet::new();
    let mut identities = HashMap::new();
    for path in paths {
        let held = match admit(project, &path, false)
            .map_err(|d| anyhow::anyhow!(d.message))
            .and_then(HeldInput::open)
        {
            Ok(held) => held,
            Err(e) => {
                diagnostics.push(refusal(&path, e));
                continue;
            }
        };
        if !admitted.insert(path_identity_key(&path)) {
            continue;
        }
        let source = match held.observe() {
            Ok(source) => {
                if let Some(first) = identities.get(&source.identity()) {
                    diagnostics.push(refusal(&path, format!("same file as {first}")));
                } else {
                    identities.insert(source.identity(), path);
                }
                Some(source)
            }
            Err(e) => {
                diagnostics.push(refusal(&path, e));
                None
            }
        };
        inputs.push(Input {
            held,
            source,
            formatted: None,
        });
    }
    if diagnostics.is_empty() {
        for input in &mut inputs {
            match input.format() {
                Ok(output) => input.formatted = Some(output),
                Err(e) => diagnostics.push(refusal(&input.held.target.relative, e)),
            }
        }
    }
    inputs
}
