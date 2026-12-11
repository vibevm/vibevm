//! The recipe contract (PROP-081 §2) and the area of an edition (PROP-081 #EDITION-AREA).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#RECIPE-CONTRACT");

use crate::Diagnostic;
use specmark::spec;
use std::{collections::BTreeMap, fmt};
use vibe_core::manifest::{
    SourceDescriptor,
    change::{ChangeDocumentRole, OperationClass},
};

/// The dialect, edition and revision that identify a recipe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#RECIPE-ID")]
pub struct RecipeId {
    pub dialect: &'static str,
    pub edition: &'static str,
    pub revision: u32,
}

impl fmt::Display for RecipeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}#{}", self.dialect, self.edition, self.revision)
    }
}

/// The space a lowered document or change belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#RECIPE-TYPES")]
pub enum Space {
    Baseline,
    Change,
    Closed,
}

impl Space {
    /// The spelling of this space in a lowered manifest.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#RECIPE-TYPES")]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Baseline => "baseline",
            Self::Change => "change",
            Self::Closed => "closed",
        }
    }
}

/// One file with its relative path and exact source bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-SOURCE-TREE")]
pub struct SourceFile {
    pub path: String,
    pub bytes: Vec<u8>,
}

/// The ordered source files of one declared dialect directory.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-SOURCE-TREE")]
pub struct SourceTree {
    pub files: Vec<SourceFile>,
}

/// A unit’s source line range and dialect attributes.
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#UNIT-ORIGIN")]
pub struct UnitOrigin {
    pub id: String,
    pub start_line: u32,                 // 1-based, inclusive
    pub end_line: u32,                   // 1-based, inclusive
    pub attrs: BTreeMap<String, String>, // dialect values, LOWERED-MANIFEST-UNIT-ATTRS
}

/// Authored range of a fact, separate from the section-only manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialectFactOrigin {
    pub id: String,
    pub start_line: u32,
    pub end_line: u32,
}

/// A document below the mount with its source and unit origins.
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-DOCUMENT")]
pub struct LoweredDocument {
    pub path: String, // document path below the mount, without extension
    pub space: Space,
    pub change: Option<String>, // change name when space is Change or Closed
    pub source: String,         // source file path
    pub doc: vibe_specdoc::doc::SpecDoc,
    pub fact_origins: Vec<DialectFactOrigin>,
    pub units: Vec<UnitOrigin>, // id, start_line, end_line (1-based, inclusive) in the source file
}

/// A source path and the role it plays in its change.
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#RECIPE-TYPES")]
pub struct RoleFile {
    pub path: String, // relative to the declared directory
    pub role: ChangeDocumentRole,
}

/// One change lowered from its edition’s source files.
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#RECIPE-TYPES")]
pub struct LoweredChange {
    pub name: String,                      // the change name the edition gives
    pub space: Space,                      // Change, or Closed for an archived change
    pub directory: String,                 // change directory, relative to the declared directory
    pub operations: Vec<LoweredOperation>, // in the order the edition defines
    pub questions: Vec<LoweredQuestion>,   // PROP-083#LOWERED-CHANGE-FIELDS
    pub work_items: Vec<LoweredWorkItem>,  // PROP-083#LOWERED-CHANGE-FIELDS
    pub roles: Vec<RoleFile>,              // the files of the change directory that have a role
}

/// A change operation and the source lines that declared it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#RECIPE-TYPES")]
pub struct LoweredOperation {
    pub id: String,                                  // operation id, unique in the change
    pub class: OperationClass,                       // Add, Replace, Retext, Remove, Rename, Move
    pub document: String,                            // document path of the target, below the mount
    pub target: String, // id of the target unit; for Add, the id of the new unit
    pub parent: Option<String>, // Add and Move: id of the parent unit; None is the top level
    pub base: Option<String>, // "absent", "sha256:" and 64 hex digits, or None while unpinned
    pub to_key: Option<String>, // Rename
    pub reason: Option<String>, // Remove
    pub heir: Option<String>, // Remove: a full spec:// address
    pub payload: Option<vibe_specdoc::doc::Section>, // Add, Replace, Retext
    pub source: String, // source file, relative to the declared directory
    pub start_line: u32,
    pub end_line: u32,
}

/// A reference to a document or one of its units below the mount.
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#LOWERED-CHANGE-FIELDS")]
pub struct UnitRef {
    pub document: String,   // document path below the mount, without extension
    pub id: Option<String>, // unit id; None names the whole document
}

/// Whether a clarification question has an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#LOWERED-CHANGE-FIELDS")]
pub enum QuestionState {
    Open,
    Answered,
}

/// A clarification question, its subject and its source location.
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#LOWERED-CHANGE-FIELDS")]
pub struct LoweredQuestion {
    pub id: String, // q-1, q-2, … in source order
    pub text: String,
    pub state: QuestionState,
    pub answer: Option<String>,  // Answered only
    pub session: Option<String>, // YYYY-MM-DD of the clarification session
    pub about: UnitRef,
    pub source: String, // source file, relative to the declared directory
    pub line: u32,
}

/// A work item and the units it serves.
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#LOWERED-CHANGE-FIELDS")]
pub struct LoweredWorkItem {
    pub id: String, // work-t012
    pub group: Option<String>,
    pub parallel: bool,
    pub serves: Vec<UnitRef>, // every id is Some
    pub checked: bool,        // an observation, never completion
    pub source: String,
    pub line: u32,
}

/// The documents, changes and diagnostics produced by one lowering.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#RECIPE-CONTRACT")]
pub struct Lowered {
    pub documents: Vec<LoweredDocument>,
    pub changes: Vec<LoweredChange>,
    pub diagnostics: Vec<Diagnostic>,
}

/// A lowering recipe: a pure function from one source tree to lowered
/// documents, lowered changes and diagnostics. `lower` never panics and
/// never fails; a problem in the source is a diagnostic.
///
/// ```
/// use vibe_dialect::{Lowered, LoweringRecipe, RecipeId, SourceTree};
/// struct Empty;
/// impl LoweringRecipe for Empty {
///     fn id(&self) -> RecipeId {
///         RecipeId { dialect: "example", edition: "1.0", revision: 1 }
///     }
///     fn lower(&self, _input: &SourceTree) -> Lowered {
///         Lowered::default()
///     }
/// }
/// assert_eq!(Empty.id().to_string(), "example/1.0#1");
/// assert!(Empty.lower(&SourceTree::default()).documents.is_empty());
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#RECIPE-CONTRACT")]
pub trait LoweringRecipe {
    /// The constant id of the recipe.
    fn id(&self) -> RecipeId;
    /// Everything the edition makes of one source tree.
    fn lower(&self, input: &SourceTree) -> Lowered;
}

/// One part of the area of an edition, relative to the declared directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#EDITION-AREA")]
pub enum AreaPath {
    /// Every path.
    All,
    /// Every path below this directory.
    Under(&'static str),
    /// Exactly this path.
    File(&'static str),
}

/// Directories a walk never enters directly below the declared directory;
/// `.git` is never entered at any depth.
pub const SKIPPED_DIRECTORY_NAMES: [&str; 5] =
    ["vibevm", ".vibe", ".git", "target", "node_modules"];

/// Whether a walk may pass through `directory` (relative to the declared directory).
fn walk_reaches(directory: &str) -> bool {
    directory.split('/').enumerate().all(|(depth, name)| {
        name != ".git" && !(depth == 0 && SKIPPED_DIRECTORY_NAMES.contains(&name))
    })
}

fn inside(path: &str, directory: &str) -> bool {
    path.strip_prefix(directory)
        .is_some_and(|rest| rest.starts_with('/'))
}

/// True when the file `path` is in the area and a walk may reach it.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#EDITION-AREA")]
pub fn in_area(area: &[AreaPath], path: &str) -> bool {
    let reachable = path
        .rsplit_once('/')
        .is_none_or(|(parent, _)| walk_reaches(parent));
    reachable
        && area.iter().any(|part| match part {
            AreaPath::All => true,
            AreaPath::Under(directory) => inside(path, directory),
            AreaPath::File(file) => path == *file,
        })
}

/// True when a walk may enter `directory` and a file of the area may lie below it.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#EDITION-AREA")]
pub fn may_enter(area: &[AreaPath], directory: &str) -> bool {
    walk_reaches(directory)
        && area.iter().any(|part| match part {
            AreaPath::All => true,
            AreaPath::Under(under) => {
                directory == *under || inside(directory, under) || inside(under, directory)
            }
            AreaPath::File(file) => inside(file, directory),
        })
}

/// The source tree of one dialect row, built from files of its node: `directory`
/// is the row's declared directory (`.` for the node root), each input file
/// carries its node path, `node_rows` are the source rows of the node. A file is
/// kept when it lies below `directory`, its path relative to `directory` is in
/// `area`, it lies in no mount directory of `node_rows` and it is no generated
/// boot output; the result is sorted by path in byte order and a repeated path
/// keeps its first file.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-SOURCE-TREE")]
pub fn source_tree(
    directory: &str,
    area: &[AreaPath],
    node_rows: &[SourceDescriptor],
    node_files: Vec<SourceFile>,
) -> SourceTree {
    let mut files: Vec<SourceFile> = node_files
        .into_iter()
        .filter_map(|file| {
            if vibe_core::manifest::in_mount_directory(node_rows, &file.path)
                || vibe_core::layout::is_generated_boot_output(std::path::Path::new(&file.path))
            {
                return None;
            }
            let relative = if directory == "." {
                file.path.clone()
            } else {
                file.path
                    .strip_prefix(directory)?
                    .strip_prefix('/')?
                    .to_string()
            };
            in_area(area, &relative).then_some(SourceFile {
                path: relative,
                bytes: file.bytes,
            })
        })
        .collect();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files.dedup_by(|later, earlier| later.path == earlier.path);
    SourceTree { files }
}
