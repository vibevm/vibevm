//! Reading the bodies of `spec.md` (PROP-083 section 4): the scenario blocks
//! of the user stories, with the continuation lines of their items.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#ACCEPTANCE-SCENARIOS-BLOCK");

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;
use specmark::spec;
use vibe_specdoc::UnitKind;

use super::STORY_LABEL;
use crate::speckit::body::{BodyPlan, ItemUnit, UnitHead};
use crate::speckit::lex::{Lexed, captures, group, pattern};

static SCENARIO_ITEM: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"^([0-9]+)\. (.+)$"));

/// The line that starts a scenario block (#ACCEPTANCE-SCENARIOS-BLOCK).
const SCENARIO_START: &str = "**Acceptance Scenarios**:";

/// What the edition looks for in one body.
#[derive(Debug, Clone, Copy, Default)]
struct Role<'a> {
    /// The key of the user story unit whose body this is.
    story: Option<&'a str>,
}

/// The plan of every body of `spec.md`: `plans[0]` for the preamble and
/// `plans[h + 1]` for the body of heading `h`.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#ACCEPTANCE-SCENARIOS-BLOCK")]
pub fn plans(lexed: &Lexed, heads: &[Option<UnitHead>]) -> Vec<BodyPlan> {
    let mut plans = vec![scan(lexed, lexed.body(None), Role::default())];
    for index in 0..lexed.headings.len() {
        plans.push(scan(lexed, lexed.body(Some(index)), role(heads, index)));
    }
    plans
}

fn role(heads: &[Option<UnitHead>], index: usize) -> Role<'_> {
    let head = heads.get(index).and_then(Option::as_ref);
    Role {
        story: head
            .filter(|head| head.label.as_deref() == Some(STORY_LABEL))
            .map(|head| head.key.as_str()),
    }
}

/// Read one body: the scenario blocks of a story body.
fn scan(lexed: &Lexed, range: Range<usize>, role: Role<'_>) -> BodyPlan {
    let mut plan = BodyPlan::default();
    let mut scenarios = 0usize;
    let mut index = range.start;
    while index < range.end {
        let Some(line) = lexed.lines.get(index) else {
            break;
        };
        if let Some(story) = role
            .story
            .filter(|_| !line.masked && line.text == SCENARIO_START)
        {
            let drafts = scenario_block(lexed, index, range.end);
            if let Some(last) = drafts.last().map(|draft| draft.last) {
                plan.consumed.push(index);
                for draft in drafts {
                    scenarios += 1;
                    plan.items.push(scenario(story, scenarios, draft));
                }
                index = last + 1;
                continue;
            }
        }
        index += 1;
    }
    plan
}

/// An item line and its continuation lines (#FUNCTIONAL-REQUIREMENT-CONTINUATION).
struct Draft {
    first: usize,
    last: usize,
    /// One text line per source line from `first` to `last`: the item's own
    /// text, then each continuation line without its indentation, blank
    /// lines kept blank.
    lines: Vec<String>,
}

/// The item whose line is `first` and whose own text is `text`.
fn item_lines(lexed: &Lexed, first: usize, end: usize, text: &str) -> Draft {
    let mut draft = Draft {
        first,
        last: first,
        lines: vec![text.to_string()],
    };
    let mut cursor = first + 1;
    while cursor < end {
        let Some(line) = lexed.lines.get(cursor) else {
            break;
        };
        if line.masked {
            break;
        }
        if line.is_blank() {
            cursor += 1;
            continue;
        }
        if !is_continuation(&line.text) {
            break;
        }
        while draft.lines.len() < cursor - first {
            draft.lines.push(String::new());
        }
        draft.lines.push(strip_indent(&line.text).to_string());
        draft.last = cursor;
        cursor += 1;
    }
    draft
}

/// A line that is not blank and starts with two spaces or a tab.
fn is_continuation(text: &str) -> bool {
    !text.is_empty() && (text.starts_with("  ") || text.starts_with('\t'))
}

/// A continuation line without its first two spaces or its first tab.
fn strip_indent(text: &str) -> &str {
    text.strip_prefix("  ")
        .or_else(|| text.strip_prefix('\t'))
        .unwrap_or(text)
}

/// The items of the scenario block that starts at line `start`
/// (#ACCEPTANCE-SCENARIOS-BLOCK); empty when no item follows.
fn scenario_block(lexed: &Lexed, start: usize, end: usize) -> Vec<Draft> {
    let mut drafts = Vec::new();
    let mut cursor = start + 1;
    while cursor < end {
        let Some(line) = lexed.lines.get(cursor) else {
            break;
        };
        if line.masked {
            break;
        }
        if line.is_blank() {
            cursor += 1;
            continue;
        }
        let Some(found) = captures(&SCENARIO_ITEM, &line.text) else {
            break;
        };
        let draft = item_lines(lexed, cursor, end, group(&found, 2));
        cursor = draft.last + 1;
        drafts.push(draft);
    }
    drafts
}

/// The unit of the `position`-th scenario item of the story `story`
/// (#ACCEPTANCE-SCENARIO-ITEM, #ACCEPTANCE-SCENARIO-KEY).
fn scenario(story: &str, position: usize, draft: Draft) -> ItemUnit {
    let key = format!("{story}-AC{position}");
    ItemUnit {
        head: UnitHead {
            id: key.clone(),
            key: key.clone(),
            kind: Some(UnitKind::Scenario),
            label: None,
            title: key,
            attrs: BTreeMap::new(),
        },
        first: draft.first,
        last: draft.last,
        text: draft.lines.join("\n"),
        relations: Vec::new(),
    }
}
