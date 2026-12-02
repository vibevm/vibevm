//! The diagnostics of the edition `speckit/1.4` (PROP-083 section 10).
//!
//! One function per rule, each with the code, the severity and the exact
//! message of its fact; in a message a name in braces is the value the rule
//! names and every other character is literal. `file` is the source file,
//! relative to the declared directory. A recipe never sets `address` or
//! `fix`, and a diagnostic never stops lowering (#DIAGNOSTIC-FORM).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#DIAGNOSTIC-FORM");

use crate::diagnostic::{self as codes, Diagnostic, Severity};
use std::collections::BTreeMap;

/// One diagnostic of this edition; `lines` are its first and last line.
fn make(
    severity: Severity,
    code: &'static str,
    file: &str,
    lines: Option<(u32, u32)>,
    message: String,
) -> Diagnostic {
    Diagnostic {
        severity,
        code,
        message,
        file: Some(file.to_string()),
        start_line: lines.map(|(first, _)| first),
        end_line: lines.map(|(_, last)| last),
        address: None,
        fix: None,
    }
}

/// #RULE-UNCLOSED-REGION for a fence opened at `line`; the file ends at `last`.
pub fn unclosed_fence(file: &str, line: u32, last: u32) -> Diagnostic {
    make(
        Severity::Warning,
        codes::UNSUPPORTED_CONSTRUCT,
        file,
        Some((line, last)),
        format!(
            "the fence opened at line {line} is never closed; every later line of the file is its content"
        ),
    )
}

/// #RULE-UNCLOSED-REGION for an HTML comment opened at `line`.
pub fn unclosed_comment(file: &str, line: u32, last: u32) -> Diagnostic {
    make(
        Severity::Warning,
        codes::UNSUPPORTED_CONSTRUCT,
        file,
        Some((line, last)),
        format!(
            "the comment opened at line {line} is never closed; every later line of the file is its content"
        ),
    )
}

/// #RULE-NOT-UTF8: a file the edition would lower is not valid UTF-8.
pub fn not_utf8(file: &str) -> Diagnostic {
    make(
        Severity::Error,
        codes::UNSUPPORTED_CONSTRUCT,
        file,
        None,
        format!("file `{file}` is not valid UTF-8; it is not lowered"),
    )
}

/// #RULE-STRAY-FILE: a file directly in `specs/`.
pub fn stray_file(file: &str) -> Diagnostic {
    make(
        Severity::Info,
        codes::UNSUPPORTED_CONSTRUCT,
        file,
        None,
        format!(
            "file `{file}` lies directly in `specs/` and belongs to no feature; it is not lowered"
        ),
    )
}

/// #RULE-NON-MARKDOWN-FILE: a file of a feature whose name does not end with `.md`.
pub fn non_markdown_file(file: &str) -> Diagnostic {
    make(
        Severity::Info,
        codes::UNSUPPORTED_CONSTRUCT,
        file,
        None,
        format!("file `{file}` is not Markdown; it is not lowered"),
    )
}

/// #RULE-FEATURE-NAME-REFUSED: a file below `specs/<name>/` with a refused name.
pub fn feature_name_refused(file: &str, name: &str) -> Diagnostic {
    make(
        Severity::Info,
        codes::UNSUPPORTED_CONSTRUCT,
        file,
        None,
        format!(
            "file `{file}` lies in `specs/{name}`, whose name is outside `[0-9A-Za-z][0-9A-Za-z_-]*`; it is not lowered"
        ),
    )
}

/// #FEATURE-DOCUMENT-PATHS: PROP-079 refuses the document path of a file.
pub fn document_path_refused(file: &str, path: &str) -> Diagnostic {
    make(
        Severity::Warning,
        codes::UNSUPPORTED_CONSTRUCT,
        file,
        None,
        format!(
            "file `{file}` gives the document path `{path}`, which PROP-079 does not admit; it is not lowered"
        ),
    )
}

/// PROP-081 #LOWERED-DOCUMENT: a document path equal to an earlier one
/// without regard to letter case.
pub fn path_collision(file: &str, path: &str, first_file: &str, first_path: &str) -> Diagnostic {
    make(
        Severity::Error,
        codes::UNSUPPORTED_CONSTRUCT,
        file,
        None,
        format!(
            "file `{file}` gives the document path `{path}`, which equals `{first_path}` of file `{first_file}` when letter case is ignored; it is not lowered"
        ),
    )
}

/// The keys of the units that one file opened, each with the line that
/// opened it (#RULE-DUPLICATE-ID).
#[derive(Debug, Default)]
pub struct Keys(BTreeMap<String, u32>);

impl Keys {
    /// Claim `key` for the unit opened at `line`; a key claimed before gives
    /// back the line that claimed it first.
    pub fn claim(&mut self, key: &str, line: u32) -> Result<(), u32> {
        if let Some(first) = self.0.get(key) {
            return Err(*first);
        }
        self.0.insert(key.to_string(), line);
        Ok(())
    }
}

/// #RULE-DUPLICATE-ID: `key` at `line` repeats the key of line `first`.
pub fn duplicate_key(file: &str, key: &str, line: u32, first: u32) -> Diagnostic {
    make(
        Severity::Error,
        codes::DUPLICATE_KEY,
        file,
        Some((line, line)),
        format!("`{key}` at line {line} repeats `{key}` of line {first}; only line {first} counts"),
    )
}

/// #RULE-MALFORMED-ID: `id` at `line` is not a valid `what`; `form` names the form.
pub fn invalid_key(file: &str, id: &str, line: u32, what: &str, form: &str) -> Diagnostic {
    make(
        Severity::Error,
        codes::INVALID_KEY,
        file,
        Some((line, line)),
        format!("`{id}` at line {line} is not a valid {what}: {form}"),
    )
}

/// #RULE-AMBIGUOUS-STORY-NUMBER: the story number at `line` was used at line `first`.
pub fn ambiguous_story(file: &str, number: &str, line: u32, first: u32) -> Diagnostic {
    make(
        Severity::Error,
        codes::AMBIGUOUS_KEY,
        file,
        Some((line, line)),
        format!(
            "user story number {number} at line {line} is already used at line {first}; only line {first} gives the unit `US{number}`"
        ),
    )
}

/// #RULE-STORY-HEADER-NEAR-MISS: a level-3 heading that starts like a story.
pub fn story_header_near_miss(file: &str, line: u32) -> Diagnostic {
    make(
        Severity::Warning,
        codes::UNSUPPORTED_CONSTRUCT,
        file,
        Some((line, line)),
        format!(
            "heading at line {line} starts like a user story but does not match `### User Story <N> - <title> (Priority: P<k>)`; it is not a unit"
        ),
    )
}

/// #RULE-INCOMPLETE-MARKER: a line holds an incomplete clarification marker.
pub fn incomplete_marker(file: &str, line: u32) -> Diagnostic {
    make(
        Severity::Warning,
        codes::UNSUPPORTED_CONSTRUCT,
        file,
        Some((line, line)),
        format!(
            "line {line} holds `[NEEDS CLARIFICATION` without a complete `[NEEDS CLARIFICATION: <question>]`; no question is recorded"
        ),
    )
}

/// #RULE-CLARIFICATION-NEAR-MISS: a `- Q: ` line of another form.
pub fn clarification_near_miss(file: &str, line: u32) -> Diagnostic {
    make(
        Severity::Warning,
        codes::UNSUPPORTED_CONSTRUCT,
        file,
        Some((line, line)),
        format!(
            "line {line} starts like a clarification but does not match `- Q: <question> \u{2192} A: <answer>`; no question is recorded"
        ),
    )
}

/// #RULE-TASK-NEAR-MISS: a checkbox line that gives no work item.
pub fn task_near_miss(file: &str, line: u32) -> Diagnostic {
    make(
        Severity::Warning,
        codes::UNSUPPORTED_CONSTRUCT,
        file,
        Some((line, line)),
        format!(
            "line {line} is a checkbox line but not a task line of the form `- [ ] T<digits> [P] [US<N>] <text>`"
        ),
    )
}

/// #RULE-TASK-UNKNOWN-STORY: a task serves a story its feature lacks.
pub fn task_unknown_story(
    file: &str,
    task: &str,
    story: &str,
    feature: &str,
    line: u32,
) -> Diagnostic {
    make(
        Severity::Error,
        codes::LINK_MISSING,
        file,
        Some((line, line)),
        format!(
            "task `{task}` serves `{story}`, but feature `{feature}` has no user story `{story}`"
        ),
    )
}

/// #RULE-SCENARIO-OUTSIDE-STORY.
pub fn scenario_outside_story(file: &str, line: u32) -> Diagnostic {
    make(
        Severity::Warning,
        codes::UNSUPPORTED_CONSTRUCT,
        file,
        Some((line, line)),
        format!("acceptance scenarios at line {line} lie outside a user story; they stay text"),
    )
}

/// #RULE-EMPTY-SCENARIO-BLOCK.
pub fn empty_scenario_block(file: &str, line: u32) -> Diagnostic {
    make(
        Severity::Warning,
        codes::UNSUPPORTED_CONSTRUCT,
        file,
        Some((line, line)),
        format!(
            "`**Acceptance Scenarios**:` at line {line} is not followed by a numbered item; no scenario unit is made"
        ),
    )
}

/// #RULE-ITEM-NEAR-MISS.
pub fn item_near_miss(file: &str, line: u32) -> Diagnostic {
    make(
        Severity::Warning,
        codes::UNSUPPORTED_CONSTRUCT,
        file,
        Some((line, line)),
        format!(
            "line {line} looks like a requirement or criterion item but does not match `- **FR-<digits>**: <text>` or `- **SC-<digits>**: <text>`; it stays text"
        ),
    )
}

/// #RULE-ITEM-OUTSIDE-SECTION for a functional requirement item.
pub fn requirement_outside_section(file: &str, line: u32) -> Diagnostic {
    make(
        Severity::Warning,
        codes::UNSUPPORTED_CONSTRUCT,
        file,
        Some((line, line)),
        format!(
            "line {line} is a functional requirement item outside `### Functional Requirements`; it stays text"
        ),
    )
}

/// #RULE-ITEM-OUTSIDE-SECTION for a success criterion item.
pub fn criterion_outside_section(file: &str, line: u32) -> Diagnostic {
    make(
        Severity::Warning,
        codes::UNSUPPORTED_CONSTRUCT,
        file,
        Some((line, line)),
        format!(
            "line {line} is a success criterion item outside `## Success Criteria`; it stays text"
        ),
    )
}

/// #RULE-LAZY-CONTINUATION.
pub fn lazy_continuation(file: &str, line: u32) -> Diagnostic {
    make(
        Severity::Warning,
        codes::UNSUPPORTED_CONSTRUCT,
        file,
        Some((line, line)),
        format!(
            "line {line} continues an item without indentation; indent it by two spaces to make it part of the item"
        ),
    )
}

/// #RULE-REQUIREMENT-WITHOUT-MODAL-WORD over the lines `first` to `last` of the unit.
pub fn no_modal_word(file: &str, key: &str, first: u32, last: u32) -> Diagnostic {
    make(
        Severity::Warning,
        codes::NO_MODAL_WORD,
        file,
        Some((first, last)),
        format!("functional requirement `{key}` has neither MUST nor SHALL"),
    )
}

/// #RULE-INVALID-TRAILER: a trailer without a spec:// address with an anchor.
pub fn invalid_trailer(file: &str, trailer: &str, line: u32) -> Diagnostic {
    make(
        Severity::Warning,
        codes::UNSUPPORTED_CONSTRUCT,
        file,
        Some((line, line)),
        format!(
            "trailer `{trailer}` at line {line} holds no spec:// address with an anchor; it stays text"
        ),
    )
}
