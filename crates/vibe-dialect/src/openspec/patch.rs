//! The patch backend of the edition openspec/2.2 (PROP-082 section 10): a
//! fold rewrites the capability specs a team edits, block by block, and
//! normalises the whole file.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#PATCH-BACKEND-OUTPUT");

use std::collections::BTreeMap;
use std::ops::Range;

use specmark::spec;
use vibe_core::manifest::change::OperationClass;
use vibe_specdoc::names::encode_title;

use crate::diagnostic::{
    Diagnostic, Severity, TARGET_MISSING, UNSUPPORTED_TARGET_FORMAT, sort_diagnostics,
};
use crate::openspec::baseline::is_named_boundary;
use crate::openspec::change::delta::read_delta_spec;
use crate::openspec::change::document::new_capability_purpose;
use crate::openspec::lex::{Lexed, is_blank, lex, mask_fences};
use crate::openspec::{OpenSpec22, diagnostic};
use crate::patch::{PatchBackend, PlannedOperation, TextEdit};
use crate::recipe::SourceTree;

/// One requirement block of a capability spec: the key of its header and its lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequirementBlock {
    pub key: String,
    pub lines: Vec<String>,
}

/// A capability spec cut into pieces, each as lines of its normalised text.
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#PATCH-BLOCK-BOUNDARIES")]
pub struct Pieces {
    /// Every line before the heading of the Requirements section.
    pub before: Vec<String>,
    /// The heading line of the Requirements section.
    pub header: String,
    /// The lines after the heading up to the first requirement header of the section.
    pub preamble: Vec<String>,
    /// The requirement blocks of the section, in source order.
    pub blocks: Vec<RequirementBlock>,
    /// Every line from the first section boundary after the Requirements section.
    pub after: Vec<String>,
}

/// Cut a capability spec into its pieces; `None` when it has no Requirements section.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#PATCH-BLOCK-BOUNDARIES")]
pub fn cut(lexed: &Lexed) -> Option<Pieces> {
    let n = lexed.len();
    let header = (0..n).find(|&i| {
        lexed.is_boundary(i)
            && lexed
                .lines
                .get(i)
                .is_some_and(|line| is_named_boundary(line, "Requirements"))
    })?;
    let end = (header + 1..n).find(|&i| lexed.is_boundary(i)).unwrap_or(n);
    let starts: Vec<usize> = (header + 1..end)
        .filter(|&i| lexed.requirement_header(i).is_some())
        .collect();
    let lines = |range: Range<usize>| {
        lexed
            .lines
            .get(range)
            .map(<[String]>::to_vec)
            .unwrap_or_default()
    };
    let blocks = starts
        .iter()
        .enumerate()
        .map(|(k, &start)| RequirementBlock {
            key: lexed.requirement_header(start).unwrap_or_default(),
            lines: lines(start..starts.get(k + 1).copied().unwrap_or(end)),
        })
        .collect();
    Some(Pieces {
        before: lines(0..header),
        header: lexed.lines.get(header).cloned().unwrap_or_default(),
        preamble: lines(header + 1..starts.first().copied().unwrap_or(end)),
        blocks,
        after: lines(end..n),
    })
}

/// The new bytes of a capability spec from the raw texts of its pieces:
/// the whitespace at the end of each piece removed, empty pieces dropped,
/// one empty line between two pieces, every run of two or more blank lines
/// outside fences replaced by one empty line, whitespace at the end removed
/// and one LF appended, and every LF written as CR LF when `crlf`.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#PATCH-NORMALISATION")]
pub fn normalise(pieces: &[String], crlf: bool) -> Vec<u8> {
    let joined = pieces
        .iter()
        .map(|piece| piece.trim_end())
        .filter(|piece| !piece.is_empty())
        .collect::<Vec<&str>>()
        .join("\n\n");
    let lines: Vec<String> = joined.split('\n').map(str::to_string).collect();
    let masked = mask_fences(&lines);
    let mut kept: Vec<&str> = Vec::with_capacity(lines.len());
    let mut run: Vec<&str> = Vec::new();
    for (line, masked) in lines.iter().zip(masked) {
        if !masked && is_blank(line) {
            run.push(line);
            continue;
        }
        flush(&mut kept, &mut run);
        kept.push(line);
    }
    flush(&mut kept, &mut run);
    let mut text = kept.join("\n");
    text.truncate(text.trim_end().len());
    text.push('\n');
    if crlf {
        text.replace('\n', "\r\n").into_bytes()
    } else {
        text.into_bytes()
    }
}

/// A run of two or more blank lines becomes one empty line; a single blank line stays as it is.
fn flush<'a>(kept: &mut Vec<&'a str>, run: &mut Vec<&'a str>) {
    if run.len() >= 2 {
        kept.push("");
        run.clear();
    } else {
        kept.append(run);
    }
}

impl PatchBackend for OpenSpec22 {
    fn plan(
        &self,
        input: &SourceTree,
        operations: &[PlannedOperation],
    ) -> Result<Vec<TextEdit>, Vec<Diagnostic>> {
        plan_edits(input, operations)
    }
}

/// The text edits of the edition openspec/2.2: one whole-file edit per
/// capability spec that has operations, or every diagnostic that says why not.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#PATCH-EDITS")]
pub fn plan_edits(
    input: &SourceTree,
    operations: &[PlannedOperation],
) -> Result<Vec<TextEdit>, Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    let mut by_document: BTreeMap<&str, Vec<&PlannedOperation>> = BTreeMap::new();
    for operation in operations {
        let expressible = match operation.class {
            OperationClass::Add | OperationClass::Replace | OperationClass::Remove => true,
            OperationClass::Rename => operation.to_key.is_some(),
            OperationClass::AddDoc | OperationClass::Retext | OperationClass::Move => false,
        };
        if expressible {
            by_document
                .entry(operation.document.as_str())
                .or_default()
                .push(operation);
        } else {
            diagnostics.push(error(
                UNSUPPORTED_TARGET_FORMAT,
                &spec_path(&operation.document),
                format!(
                    "operation `{}` of class `{}` has no text in the edition openspec/2.2",
                    operation.id,
                    operation.class.as_str()
                ),
            ));
        }
    }
    let mut edits = Vec::new();
    for (document, list) in by_document {
        let path = spec_path(document);
        let result = match input.files.iter().find(|file| file.path == path) {
            Some(file) => rewrite(input, &path, &file.bytes, &list),
            None => create(input, document, &path, &list),
        };
        match result {
            Ok(edit) => edits.push(edit),
            Err(found) => diagnostics.extend(found),
        }
    }
    if diagnostics.is_empty() {
        Ok(edits)
    } else {
        sort_diagnostics(&mut diagnostics);
        Err(diagnostics)
    }
}

/// The text a new capability spec starts from, for the open change `change`:
/// the title, the Purpose of the delta spec when `new_capability_purpose`
/// finds it usable or else the placeholder, and the heading of an empty
/// Requirements section, with LF line endings. A fold lowers it as the
/// current document of a capability that has no capability spec (PROP-082
/// #FOLD-CURRENT-DOCUMENTS).
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#PATCH-NEW-CAPABILITY")]
pub fn new_capability_text(input: &SourceTree, change: &str, capability: &str) -> String {
    let path = format!("changes/{change}/specs/{capability}/spec.md");
    let purpose = input
        .files
        .iter()
        .find(|file| file.path == path)
        .and_then(|file| lex(&file.bytes))
        .map(|lexed| read_delta_spec(capability, &path, lexed, &mut Vec::new()))
        .and_then(|spec| new_capability_purpose(&spec))
        .unwrap_or_else(|| {
            format!("TBD - created by archiving change {change}. Update Purpose after archive.")
        });
    format!("# {capability} Specification\n\n## Purpose\n\n{purpose}\n\n## Requirements\n")
}

/// The edit that creates a capability spec named by a delta spec; only an
/// add applies to a capability that has no capability spec.
fn create(
    input: &SourceTree,
    capability: &str,
    path: &str,
    operations: &[&PlannedOperation],
) -> Result<TextEdit, Vec<Diagnostic>> {
    let refused: Vec<Diagnostic> = operations
        .iter()
        .filter(|operation| operation.class != OperationClass::Add)
        .map(|operation| no_section(operation, path))
        .collect();
    if !refused.is_empty() {
        return Err(refused);
    }
    let change = operations
        .first()
        .map(|operation| change_of(&operation.source))
        .unwrap_or_default();
    let skeleton = new_capability_text(input, change, capability);
    let Some(pieces) = lex(skeleton.as_bytes()).as_ref().and_then(cut) else {
        return Err(operations
            .iter()
            .map(|operation| no_section(operation, path))
            .collect());
    };
    let texts = assemble(input, path, &pieces, operations)?;
    Ok(TextEdit {
        path: path.to_string(),
        start: 0,
        end: 0,
        replacement: normalise(&texts, false),
    })
}

/// The change name of a delta spec path `changes/<name>/...`, or the empty text.
fn change_of(source: &str) -> &str {
    source
        .strip_prefix("changes/")
        .and_then(|rest| rest.split('/').next())
        .unwrap_or_default()
}

/// The whole-file edit of an existing capability spec.
fn rewrite(
    input: &SourceTree,
    path: &str,
    bytes: &[u8],
    operations: &[&PlannedOperation],
) -> Result<TextEdit, Vec<Diagnostic>> {
    let Some(pieces) = lex(bytes).as_ref().and_then(cut) else {
        return Err(operations
            .iter()
            .map(|operation| no_section(operation, path))
            .collect());
    };
    let texts = assemble(input, path, &pieces, operations)?;
    let crlf = bytes.windows(2).any(|pair| pair == b"\r\n");
    Ok(TextEdit {
        path: path.to_string(),
        start: 0,
        end: bytes.len(),
        replacement: normalise(&texts, crlf),
    })
}

/// The raw texts of the new pieces: `before`, the header, the preamble, the
/// kept, replaced or renamed blocks in their old order, the added blocks in
/// the order of their entries, and `after`.
fn assemble(
    input: &SourceTree,
    path: &str,
    pieces: &Pieces,
    operations: &[&PlannedOperation],
) -> Result<Vec<String>, Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    let mut blocks: Vec<Option<String>> = pieces
        .blocks
        .iter()
        .map(|block| Some(block.lines.join("\n")))
        .collect();
    let mut added: Vec<(&str, u32, String)> = Vec::new();
    for operation in operations {
        if operation.class == OperationClass::Add {
            match source_lines(input, operation) {
                Some(text) => added.push((operation.source.as_str(), operation.start_line, text)),
                None => diagnostics.push(missing_lines(operation)),
            }
            continue;
        }
        let Some((index, block)) = pieces
            .blocks
            .iter()
            .enumerate()
            .find(|(_, block)| encode_title(&block.key).is_ok_and(|id| id == operation.target))
        else {
            diagnostics.push(error(
                TARGET_MISSING,
                path,
                format!(
                    "operation `{}` finds no requirement with the id `{}` in `{path}`",
                    operation.id, operation.target
                ),
            ));
            continue;
        };
        let text = match operation.class {
            OperationClass::Replace => match source_lines(input, operation) {
                Some(text) => Some(text),
                None => {
                    diagnostics.push(missing_lines(operation));
                    continue;
                }
            },
            OperationClass::Rename => {
                let mut lines = block.lines.clone();
                if let (Some(first), Some(to_key)) =
                    (lines.first_mut(), operation.to_key.as_deref())
                {
                    *first = format!("### Requirement: {to_key}");
                }
                Some(lines.join("\n"))
            }
            OperationClass::Remove => None,
            OperationClass::Add
            | OperationClass::AddDoc
            | OperationClass::Retext
            | OperationClass::Move => continue,
        };
        if let Some(slot) = blocks.get_mut(index) {
            *slot = text;
        }
    }
    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }
    added.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
    let mut texts = vec![
        pieces.before.join("\n"),
        pieces.header.clone(),
        pieces.preamble.join("\n"),
    ];
    texts.extend(blocks.into_iter().flatten());
    texts.extend(added.into_iter().map(|(_, _, text)| text));
    texts.push(pieces.after.join("\n"));
    Ok(texts)
}

/// The raw text of an entry (PROP-082 #DELTA-REQUIREMENT-BLOCK): the lines
/// `start_line` to `end_line` of the file `source`, after `lex`, joined
/// with LF; `None` when the file or a line is missing. The fold frames the
/// same text into the delta identity of the change.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-REQUIREMENT-BLOCK")]
pub fn block_text(
    input: &SourceTree,
    source: &str,
    start_line: u32,
    end_line: u32,
) -> Option<String> {
    let file = input.files.iter().find(|file| file.path == source)?;
    let lexed = lex(&file.bytes)?;
    let first = usize::try_from(start_line).ok()?.checked_sub(1)?;
    let last = usize::try_from(end_line).ok()?;
    if first >= last {
        return None;
    }
    lexed.lines.get(first..last).map(|lines| lines.join("\n"))
}

fn source_lines(input: &SourceTree, operation: &PlannedOperation) -> Option<String> {
    block_text(
        input,
        &operation.source,
        operation.start_line,
        operation.end_line,
    )
}

fn spec_path(document: &str) -> String {
    format!("specs/{document}/spec.md")
}

fn error(code: &'static str, file: &str, message: String) -> Diagnostic {
    diagnostic(Severity::Error, code, message, file, None)
}

fn no_section(operation: &PlannedOperation, path: &str) -> Diagnostic {
    error(
        TARGET_MISSING,
        path,
        format!(
            "operation `{}` finds no Requirements section in `{path}`",
            operation.id
        ),
    )
}

fn missing_lines(operation: &PlannedOperation) -> Diagnostic {
    error(
        TARGET_MISSING,
        &operation.source,
        format!(
            "operation `{}` copies the lines {}-{} of `{}`, which do not exist",
            operation.id, operation.start_line, operation.end_line, operation.source
        ),
    )
}
