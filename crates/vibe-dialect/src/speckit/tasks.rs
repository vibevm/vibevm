//! The task list `tasks.md` (PROP-083 section 6): every task line gives one
//! work item of the feature's change, with its group, its parallel marker,
//! the story it serves and its check mark as an observation.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#TASK-LINE");

use std::sync::LazyLock;

use regex::Regex;
use specmark::spec;

use super::lex::{Lexed, Outline, captures, group, is_match, lex, pattern};
use super::rules::{self, Keys};
use crate::diagnostic::Diagnostic;
use crate::recipe::{LoweredWorkItem, UnitRef};

static TASK_LINE: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"^- \[([ xX])\] (T[0-9]{3,58})( \[P\])?( \[(US[0-9]+)\])? (.+)$"));
static TASK_SHAPE: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"^- \[[ xX]\] (T[0-9A-Z]*)( |$)"));
static TASK_ID: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"^T[0-9]{3,58}$"));
static CHECKBOX: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"^[ \t]*[-*+] \[[ xX]\]"));

/// The work items of `specs/<feature>/tasks.md` (#TASK-LINE); `units` are
/// the unit ids of the lowered document `<feature>/spec`.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#TASK-LINE")]
pub fn work_items(
    feature: &str,
    source: &str,
    text: &str,
    units: &[String],
) -> (Vec<LoweredWorkItem>, Vec<Diagnostic>) {
    let lexed = lex(source, text, Outline::Plain);
    let mut items = Vec::new();
    let mut diagnostics = Vec::new();
    let mut keys = Keys::default();
    for (index, line) in lexed.lines.iter().enumerate() {
        if line.masked {
            continue;
        }
        if let Some(parts) = captures(&TASK_LINE, &line.text) {
            let task = group(&parts, 2);
            let description = group(&parts, 6);
            if description.starts_with("[P]") || starts_with_story_label(description) {
                diagnostics.push(rules::task_near_miss(source, line.number));
                continue;
            }
            if let Err(first) = keys.claim(task, line.number) {
                diagnostics.push(rules::duplicate_key(source, task, line.number, first));
                continue;
            }
            let story = parts.get(5).map(|found| found.as_str());
            if let Some(story) = story
                && !units.iter().any(|unit| unit == story)
            {
                diagnostics.push(rules::task_unknown_story(
                    source,
                    task,
                    story,
                    feature,
                    line.number,
                ));
            }
            items.push(LoweredWorkItem {
                id: format!("work-t{}", task.get(1..).unwrap_or_default()),
                group: phase(&lexed, index),
                parallel: parts.get(3).is_some(),
                serves: story
                    .map(|story| UnitRef {
                        document: format!("{feature}/spec"),
                        id: Some(story.to_string()),
                    })
                    .into_iter()
                    .collect(),
                checked: group(&parts, 1) != " ",
                source: source.to_string(),
                line: line.number,
            });
            continue;
        }
        if let Some(parts) = captures(&TASK_SHAPE, &line.text)
            && !is_match(&TASK_ID, group(&parts, 1))
        {
            diagnostics.push(rules::invalid_key(
                source,
                group(&parts, 1),
                line.number,
                "task id",
                "the form is T followed by 3 to 58 digits",
            ));
            continue;
        }
        if is_match(&CHECKBOX, &line.text) {
            diagnostics.push(rules::task_near_miss(source, line.number));
        }
    }
    (items, diagnostics)
}

/// A description that starts with `[US` and a digit: the markers are out of order.
fn starts_with_story_label(description: &str) -> bool {
    description
        .strip_prefix("[US")
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
}

/// #TASK-PHASE-GROUP: the text of the nearest level-2 heading line above line
/// `index`, when it holds no control character.
fn phase(lexed: &Lexed, index: usize) -> Option<String> {
    lexed
        .headings
        .iter()
        .rev()
        .find(|heading| heading.level == 2 && heading.line < index)
        .map(|heading| heading.text.clone())
        .filter(|text| !text.chars().any(char::is_control))
}
