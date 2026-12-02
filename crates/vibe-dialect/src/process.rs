//! The standard processes of PROP-084: per dialect edition one named, ordered
//! list of artifacts, and one for the native form, compiled in as data.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-084#PROCESS-IS-EDITION-DATA");

/// Validation of authored process definitions.
pub mod authored;
/// Typed declarations for read-only process gates.
pub mod gates;

use specmark::spec;
use std::borrow::Cow;
use vibe_core::manifest::change::{ChangeDocument, ChangeDocumentRole};

/// One file pattern of an artifact, relative to the change directory
/// (PROP-084 ##PATTERN-FORMS).
///
/// ```
/// use vibe_dialect::FilePattern;
/// let specs = FilePattern::Tree { directory: "specs".into(), extension: "md".into() };
/// assert!(specs.matches("specs/session/spec.md"));
/// assert!(!specs.matches("specs/.draft/spec.md"));
/// assert!(FilePattern::Literal("proposal.md".into()).matches("proposal.md"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-084#PATTERN-FORMS")]
pub enum FilePattern {
    /// A relative path with `/` and without `*`.
    Literal(String),
    /// `<directory>/**/*.<extension>`: every file at any depth below
    /// `directory` whose name ends with `.<extension>`.
    Tree {
        directory: String,
        extension: String,
    },
}

impl FilePattern {
    /// Whether the file `path`, relative to the change directory and
    /// `/`-separated, matches. A path with a segment that begins with `.`
    /// never matches a tree pattern.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-084#PATTERN-FORMS")]
    pub fn matches(&self, path: &str) -> bool {
        match self {
            FilePattern::Literal(literal) => path == literal,
            FilePattern::Tree {
                directory,
                extension,
            } => {
                let suffix = format!(".{extension}");
                path.strip_prefix(directory.as_str())
                    .and_then(|rest| rest.strip_prefix('/'))
                    .is_some_and(|rest| {
                        rest.split('/')
                            .all(|segment| !segment.is_empty() && !segment.starts_with('.'))
                            && rest.ends_with(&suffix)
                    })
            }
        }
    }
}

/// One part of a change (PROP-084 ##PROCESS-DEFINITION): its id, the
/// patterns of its files and the ids of the artifacts it needs, in
/// definition order.
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-084#PROCESS-DEFINITION")]
pub struct Artifact {
    pub id: Cow<'static, str>,
    pub patterns: Vec<FilePattern>,
    pub needs: Vec<Cow<'static, str>>,
}

/// A named, ordered list of artifacts (PROP-084 ##PROCESS-DEFINITION).
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-084#PROCESS-DEFINITION")]
pub struct Process {
    pub name: Cow<'static, str>,
    pub artifacts: Vec<Artifact>,
    /// Read-only gate declarations in definition order; empty for built-ins.
    pub gates: Vec<gates::GateDef>,
}

fn literal(path: &str) -> FilePattern {
    FilePattern::Literal(path.to_string())
}

fn artifact(id: &'static str, patterns: Vec<FilePattern>, needs: &[&'static str]) -> Artifact {
    Artifact {
        id: Cow::Borrowed(id),
        patterns,
        needs: needs.iter().copied().map(Cow::Borrowed).collect(),
    }
}

/// The standard process of a dialect edition: `spec-driven` for
/// `openspec/2.2`, `core` for `speckit/1.4`, `None` for every other pair.
///
/// ```
/// let process = vibe_dialect::edition_process("speckit", "1.4").unwrap();
/// assert_eq!(process.name, "core");
/// assert!(vibe_dialect::edition_process("openspec", "9.9").is_none());
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-084#OPENSPEC-STANDARD-PROCESS")]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-084#SPECKIT-STANDARD-PROCESS")]
pub fn edition_process(dialect: &str, edition: &str) -> Option<Process> {
    match (dialect, edition) {
        ("openspec", "2.2") => Some(Process {
            name: Cow::Borrowed("spec-driven"),
            gates: vec![],
            artifacts: vec![
                artifact("proposal", vec![literal("proposal.md")], &[]),
                artifact(
                    "specs",
                    vec![FilePattern::Tree {
                        directory: "specs".to_string(),
                        extension: "md".to_string(),
                    }],
                    &["proposal"],
                ),
                artifact("design", vec![literal("design.md")], &["proposal"]),
                artifact("tasks", vec![literal("tasks.md")], &["specs", "design"]),
            ],
        }),
        ("speckit", "1.4") => Some(Process {
            name: Cow::Borrowed("core"),
            gates: vec![],
            artifacts: vec![
                artifact("spec", vec![literal("spec.md")], &[]),
                artifact("plan", vec![literal("plan.md")], &["spec"]),
                artifact("tasks", vec![literal("tasks.md")], &["plan"]),
            ],
        }),
        _ => None,
    }
}

/// The standard process `native` of a native change, whose `intent`,
/// `acceptance` and `work` patterns are the paths of the `change.toml`
/// rows with that role.
///
/// ```
/// let process = vibe_dialect::native_process(&[]);
/// assert_eq!(process.name, "native");
/// assert_eq!(process.artifacts.len(), 4);
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-084#NATIVE-STANDARD-PROCESS")]
pub fn native_process(documents: &[ChangeDocument]) -> Process {
    let of = |role: ChangeDocumentRole| -> Vec<FilePattern> {
        documents
            .iter()
            .filter(|document| document.role == role)
            .map(|document| literal(&document.path))
            .collect()
    };
    Process {
        name: Cow::Borrowed("native"),
        gates: vec![],
        artifacts: vec![
            artifact("intent", of(ChangeDocumentRole::Intent), &[]),
            artifact("acceptance", of(ChangeDocumentRole::Acceptance), &[]),
            artifact(
                "delta",
                vec![literal("delta.toml")],
                &["intent", "acceptance"],
            ),
            artifact(
                "work",
                of(ChangeDocumentRole::Work),
                &["intent", "acceptance"],
            ),
        ],
    }
}
