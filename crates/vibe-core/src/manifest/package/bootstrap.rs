specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#BOOTSTRAP-MANIFEST");

use std::{collections::BTreeMap, path::Path};

use icu_normalizer::ComposingNormalizer;
use serde::{Deserialize, Serialize};
use unicode_casefold::{Locale, UnicodeCaseFold, Variant};

use super::{PackageMeta, ProcessDecl};
use crate::{manifest::declarant_path, package_ref::PackageKind};

/// The ordered files a flow can copy and the process it offers as a default.
///
/// ```
/// use vibe_core::manifest::BootstrapDecl;
/// let bootstrap = BootstrapDecl { files: vec![], default_process: None };
/// let encoded = toml::to_string(&bootstrap)?;
/// assert_eq!(toml::from_str::<BootstrapDecl>(&encoded)?, bootstrap);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BootstrapDecl {
    /// Files in declaration order; several targets may copy the same source.
    pub files: Vec<BootstrapFile>,
    /// Name of a process declared by this flow, if it offers a default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_process: Option<String>,
}

/// A single copy from the flow package into the consumer project.
///
/// ```
/// use vibe_core::manifest::BootstrapFile;
/// let file = BootstrapFile { source: "templates/task".into(), target: "tasks/first".into() };
/// let encoded = toml::to_string(&file)?;
/// assert_eq!(toml::from_str::<BootstrapFile>(&encoded)?, file);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BootstrapFile {
    /// Portable path under the flow package root.
    pub source: String,
    /// Portable path under the consumer project root.
    pub target: String,
}

#[derive(Default)]
struct TargetNode<'a> {
    spelling: &'a str,
    terminal: bool,
    children: BTreeMap<String, usize>,
}

fn component_key(component: &str) -> String {
    const NFC: icu_normalizer::ComposingNormalizerBorrowed<'static> =
        ComposingNormalizer::new_nfc();
    let folded: String = NFC
        .normalize(component)
        .case_fold_with(Variant::Full, Locale::NonTurkic)
        .collect();
    NFC.normalize(&folded).into_owned()
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-088#BOOTSTRAP-MANIFEST")]
pub(super) fn validate_bootstrap(
    bootstrap: Option<&BootstrapDecl>,
    package: Option<&PackageMeta>,
    processes: &[ProcessDecl],
) -> Result<(), String> {
    let Some(bootstrap) = bootstrap else {
        return Ok(());
    };
    if !package.is_some_and(|p| p.kind == PackageKind::Flow) {
        return Err("invalid bootstrap declaration: package.kind".into());
    }
    if bootstrap
        .default_process
        .as_ref()
        .is_some_and(|name| !processes.iter().any(|p| &p.name == name))
    {
        return Err("invalid bootstrap declaration: bootstrap.default_process".into());
    }

    const FILES: &str = "invalid bootstrap declaration: bootstrap.files";
    // Indices keep destruction iterative even for deeply nested authored paths.
    let mut nodes = vec![TargetNode::default()];
    for file in &bootstrap.files {
        declarant_path(Path::new(&file.source)).map_err(|_| FILES)?;
        let target = declarant_path(Path::new(&file.target)).map_err(|_| FILES)?;
        let mut parent = 0;
        for spelling in target.split('/') {
            if nodes[parent].terminal {
                return Err(FILES.into());
            }
            let key = component_key(spelling);
            parent = if let Some(&child) = nodes[parent].children.get(&key) {
                if nodes[child].spelling != spelling {
                    return Err(FILES.into());
                }
                child
            } else {
                let child = nodes.len();
                nodes[parent].children.insert(key, child);
                nodes.push(TargetNode {
                    spelling,
                    ..Default::default()
                });
                child
            };
        }
        if nodes[parent].terminal || !nodes[parent].children.is_empty() {
            return Err(FILES.into());
        }
        nodes[parent].terminal = true;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::manifest::Manifest;

    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#BOOTSTRAP-MANIFEST")]
    fn flow_bootstrap_manifest_normalizes_target_components() {
        let fixture = r#"[package]
group="org.demo"
name="starter"
kind="flow"
version="1.0.0"
[[process]]
name="desk"
path="desk.toml"
[bootstrap]
default_process="desk"
files=[{source="s",target="a/b"},{source="s",target="a/c"}]
"#;
        let manifest = Manifest::parse_str(fixture).unwrap();
        let encoded = toml::to_string(&manifest).unwrap();
        let decl = Manifest::parse_str(&encoded).unwrap().bootstrap.unwrap();
        assert_eq!(decl.default_process.as_deref(), Some("desk"));
        assert_eq!(
            decl.files
                .iter()
                .map(|f| (f.source.as_str(), f.target.as_str()))
                .collect::<Vec<_>>(),
            [("s", "a/b"), ("s", "a/c")]
        );

        let reject = |input: String, diagnostic: &str| {
            let error = Manifest::parse_str(&input).unwrap_err().to_string();
            assert!(error.contains(diagnostic), "{input}: {error}");
        };
        let files = "invalid bootstrap declaration: bootstrap.files";
        for (a, b) in [
            ("a/b", "A/c"),
            ("café/b", "café/c"),
            ("straße/b", "strasse/c"),
            ("dir/a/b", "dir/A/c"),
        ] {
            for (first, second) in [(a, b), (b, a)] {
                reject(
                    fixture
                        .replace("\"a/b\"", "\"FIRST\"")
                        .replace("a/c", second)
                        .replace("FIRST", first),
                    files,
                );
            }
        }
        for target in [
            "A/B", "a/b", "a", "a/b/c", "../x", "C:x", "x//y", "CON", "name.",
        ] {
            reject(fixture.replace("a/c", target), files);
        }
        for path in ["", "/x", "a/./b", "a/", "../x", "CON"] {
            reject(
                fixture.replace("source=\"s\"", &format!("source=\"{path}\"")),
                files,
            );
        }
        reject(
            fixture.replace("flow", "tool"),
            "invalid bootstrap declaration: package.kind",
        );
        reject(
            fixture.replace("default_process=\"desk\"", "default_process=\"other\""),
            "invalid bootstrap declaration: bootstrap.default_process",
        );
        reject(
            fixture.split("files=").next().unwrap().into(),
            "missing field `files`",
        );
        reject(format!("{fixture}unknown=true"), "unknown field");
        reject(
            fixture.replace("source=", "extra=true,source="),
            "unknown field",
        );
        let empty = fixture.split("default_process=").next().unwrap().to_owned() + "files=[]";
        let encoded = toml::to_string(&Manifest::parse_str(&empty).unwrap()).unwrap();
        assert!(!encoded.contains("default_process"));
        assert!(
            Manifest::parse_str(&encoded)
                .unwrap()
                .bootstrap
                .unwrap()
                .files
                .is_empty()
        );

        let mut edited = manifest;
        edited.bootstrap.as_mut().unwrap().files[1].target = "A/c".into();
        assert!(
            toml::to_string(&edited)
                .unwrap_err()
                .to_string()
                .contains(files)
        );
    }
}
