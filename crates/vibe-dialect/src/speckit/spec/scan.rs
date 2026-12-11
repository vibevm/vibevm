//! Reading the bodies of `spec.md` (PROP-083 section 4): the scenario blocks
//! of the user stories, the functional requirement and success criterion
//! items, their continuation lines and their relation trailers.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#ACCEPTANCE-SCENARIOS-BLOCK");

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;
use specmark::spec;
use vibe_specdoc::{Relation, RelationVerb, UnitKind};

use super::STORY_LABEL;
use crate::diagnostic::Diagnostic;
use crate::speckit::body::{BodyPlan, ItemUnit, UnitHead};
use crate::speckit::enrichment::Owner;
use crate::speckit::lex::{Lexed, Line, captures, group, is_match, pattern};
use crate::speckit::rules::{self, Keys};

static SCENARIO_ITEM: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"^([0-9]+)\. (.+)$"));
static FR_SECTION: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"^### Functional Requirements( \*\([^)]*\)\*)?$"));
static SC_SECTION: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"^## Success Criteria( \*\([^)]*\)\*)?$"));
static FR_ITEM: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"^- \*\*(FR-[0-9]{3,})\*\*: (.+)$"));
static SC_ITEM: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"^- \*\*(SC-[0-9]{3,})\*\*: (.+)$"));
static FR_SHAPE: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"^- \*\*(FR-[^*]*)\*\*: (.+)$"));
static SC_SHAPE: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"^- \*\*(SC-[^*]*)\*\*: (.+)$"));
static TRAILER: LazyLock<Option<Regex>> = LazyLock::new(|| {
    pattern(r"[ \t]*\[(refines|references|supersedes|serves) (spec://[^\s\[\]#]+#[^\s\[\]]+)\]$")
});
static ITEM_NEAR_MISS: LazyLock<Option<Regex>> = LazyLock::new(|| {
    pattern(r"^[ \t]*(?:(?:[-*+]|[0-9]+[.)])[ \t]+(?:\*\*)?|\*\*)(?:FR|SC)-[0-9]")
});
static NOT_LAZY: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"^[ \t]*(?:[-*+] |[0-9]+[.)] |#)"));
static INVALID_TRAILER: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"\[(refines|references|supersedes|serves) [^\]]*\]$"));
static MODAL: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"\b(MUST|SHALL)\b"));
static ADDRESS: LazyLock<Option<Regex>> = LazyLock::new(|| {
    pattern(
        r"^spec://(?:[^/#.~]+|[^/#~]*\.[^/#~]*/[^/#@~][^/#~]*)(?:/[^/#~]+)+#[A-Za-z][A-Za-z0-9_-]*(?:\.[A-Za-z][A-Za-z0-9_-]*)*$",
    )
});

/// The line that starts a scenario block (#ACCEPTANCE-SCENARIOS-BLOCK).
const SCENARIO_START: &str = "**Acceptance Scenarios**:";
/// The label of a functional requirement unit.
const REQUIREMENT_LABEL: &str = "speckit:functional-requirement";
/// The label of a success criterion unit.
const CRITERION_LABEL: &str = "speckit:success-criterion";

/// What the edition looks for in one body.
#[derive(Debug, Clone, Copy, Default)]
struct Role<'a> {
    /// The key of the user story unit whose body this is.
    story: Option<&'a str>,
    /// The body of a functional requirements section (#FUNCTIONAL-REQUIREMENTS-SECTION).
    requirements: bool,
    /// A body that #SUCCESS-CRITERIA-SECTION names.
    criteria: bool,
    /// A level-3 section without a unit whose heading text starts with
    /// "User Story " (#RULE-SCENARIO-OUTSIDE-STORY).
    story_like: bool,
}

/// The plan of every body of `spec.md`: `plans[0]` for the preamble and
/// `plans[h + 1]` for the body of heading `h`.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#ACCEPTANCE-SCENARIOS-BLOCK")]
pub fn plans(
    source: &str,
    lexed: &Lexed,
    heads: &[Option<UnitHead>],
    keys: &mut Keys,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<BodyPlan> {
    let mut plans = Vec::with_capacity(lexed.headings.len() + 1);
    plans.push(scan(
        source,
        lexed,
        None,
        Role::default(),
        keys,
        diagnostics,
    ));
    for index in 0..lexed.headings.len() {
        let role = role(lexed, heads, index);
        plans.push(scan(source, lexed, Some(index), role, keys, diagnostics));
    }
    plans
}

/// The role of the body of heading `index`.
fn role<'a>(lexed: &Lexed, heads: &'a [Option<UnitHead>], index: usize) -> Role<'a> {
    let head = heads.get(index).and_then(Option::as_ref);
    let Some(heading) = lexed.headings.get(index) else {
        return Role::default();
    };
    let inside_criteria = heading
        .parent
        .and_then(|parent| lexed.headings.get(parent))
        .is_some_and(|parent| is_match(&SC_SECTION, parent.edition_line(lexed)));
    Role {
        story: head
            .filter(|head| head.label.as_deref() == Some(STORY_LABEL))
            .map(|head| head.key.as_str()),
        requirements: is_match(&FR_SECTION, heading.edition_line(lexed)),
        criteria: is_match(&SC_SECTION, heading.edition_line(lexed))
            || (heading.level == 3 && head.is_none() && inside_criteria),
        story_like: heading.level == 3 && head.is_none() && heading.text.starts_with("User Story "),
    }
}

/// Read the body of `heading` (`None`: the preamble).
fn scan(
    source: &str,
    lexed: &Lexed,
    heading: Option<usize>,
    role: Role<'_>,
    keys: &mut Keys,
    diagnostics: &mut Vec<Diagnostic>,
) -> BodyPlan {
    let range = lexed.body(heading);
    let mut reader = Scan {
        source,
        lexed,
        end: range.end,
        role,
        keys,
        diagnostics,
        plan: BodyPlan::default(),
        scenarios: 0,
    };
    reader.run(range.start);
    reader.plan
}

/// The state of reading one body.
struct Scan<'a, 'b> {
    source: &'a str,
    lexed: &'a Lexed,
    /// Index of the first line after the body.
    end: usize,
    role: Role<'a>,
    keys: &'b mut Keys,
    diagnostics: &'b mut Vec<Diagnostic>,
    plan: BodyPlan,
    /// The scenario items of the story read so far.
    scenarios: usize,
}

impl Scan<'_, '_> {
    /// Read the lines of the body from `start` on.
    fn run(&mut self, start: usize) {
        let lexed = self.lexed;
        let mut index = start;
        while index < self.end {
            let Some(line) = lexed.lines.get(index) else {
                break;
            };
            if line.masked || line.is_blank() {
                index += 1;
            } else if line.text == SCENARIO_START {
                index = self.scenario_start(index, line.number);
            } else if let Some(found) = item_form(self.role, &line.text) {
                index = self.item(index, line, found);
            } else {
                self.other_line(index, line);
                index += 1;
            }
        }
    }

    /// A line `**Acceptance Scenarios**:` at `index` (line `number`); gives
    /// the index to go on from (#ACCEPTANCE-SCENARIOS-BLOCK).
    fn scenario_start(&mut self, index: usize, number: u32) -> usize {
        let Some(story) = self.role.story else {
            if !self.role.story_like {
                self.plan.constructs.push(index);
                self.diagnostics
                    .push(rules::scenario_outside_story(self.source, number));
            }
            return index + 1;
        };
        let drafts = scenario_block(self.lexed, index, self.end);
        let Some(last) = drafts.last().map(|draft| draft.last) else {
            self.plan.constructs.push(index);
            self.diagnostics
                .push(rules::empty_scenario_block(self.source, number));
            return index + 1;
        };
        self.plan.consumed.push(index);
        for draft in drafts {
            self.scenarios += 1;
            self.plan.items.push(scenario(story, self.scenarios, draft));
        }
        self.after_item(last)
    }

    /// A functional requirement or success criterion item at `index`
    /// (#FUNCTIONAL-REQUIREMENT-ITEM, #SUCCESS-CRITERION-ITEM); gives the
    /// index to go on from.
    fn item(&mut self, index: usize, line: &Line, found: Found<'_>) -> usize {
        let draft = item_lines(self.lexed, index, self.end, found.text, true);
        let last = draft.last;
        match self.keys.claim(found.key, line.number) {
            Ok(()) => {
                let unit = requirement(
                    found.key,
                    found.label,
                    draft,
                    self.source,
                    line.number,
                    self.diagnostics,
                );
                self.check_item(&unit);
                self.plan.items.push(unit);
            }
            Err(first) => self.diagnostics.push(rules::duplicate_key(
                self.source,
                found.key,
                line.number,
                first,
            )),
        }
        self.after_item(last)
    }

    /// The warnings of a requirement or criterion unit (#RULE-INVALID-TRAILER,
    /// #RULE-REQUIREMENT-WITHOUT-MODAL-WORD).
    fn check_item(&mut self, unit: &ItemUnit) {
        let lexed = self.lexed;
        let first = lexed.lines.get(unit.first).map_or(0, |line| line.number);
        let last = lexed.lines.get(unit.last).map_or(0, |line| line.number);
        let last_text = unit.text.rsplit('\n').next().unwrap_or_default();
        if let Some(found) = captures(&INVALID_TRAILER, last_text) {
            self.diagnostics
                .push(rules::invalid_trailer(self.source, group(&found, 0), last));
        }
        if unit.head.label.as_deref() == Some(REQUIREMENT_LABEL) && !is_match(&MODAL, &unit.text) {
            self.diagnostics.push(rules::no_modal_word(
                self.source,
                &unit.head.key,
                first,
                last,
            ));
        }
    }

    /// The index after an item that ends at line `last`: an unindented line
    /// directly after it is a construct line (#RULE-LAZY-CONTINUATION).
    fn after_item(&mut self, last: usize) -> usize {
        let lexed = self.lexed;
        let next = last + 1;
        if next >= self.end {
            return next;
        }
        let Some(line) = lexed.lines.get(next) else {
            return next;
        };
        if line.masked
            || line.is_blank()
            || is_continuation(&line.text)
            || is_match(&NOT_LAZY, &line.text)
        {
            return next;
        }
        self.plan.constructs.push(next);
        self.diagnostics
            .push(rules::lazy_continuation(self.source, line.number));
        next + 1
    }

    /// A line that is no item: an id of the wrong form (#RULE-MALFORMED-ID),
    /// an item outside its section (#RULE-ITEM-OUTSIDE-SECTION) or a near miss
    /// (#RULE-ITEM-NEAR-MISS).
    fn other_line(&mut self, index: usize, line: &Line) {
        if let Some(found) = captures(&FR_SHAPE, &line.text) {
            if self.role.requirements {
                self.diagnostics.push(rules::invalid_key(
                    self.source,
                    group(&found, 1),
                    line.number,
                    "functional requirement id",
                    "the form is FR- followed by at least three digits",
                ));
            } else {
                self.plan.constructs.push(index);
                self.diagnostics
                    .push(rules::requirement_outside_section(self.source, line.number));
            }
            return;
        }
        if let Some(found) = captures(&SC_SHAPE, &line.text) {
            if self.role.criteria {
                self.diagnostics.push(rules::invalid_key(
                    self.source,
                    group(&found, 1),
                    line.number,
                    "success criterion id",
                    "the form is SC- followed by at least three digits",
                ));
            } else {
                self.plan.constructs.push(index);
                self.diagnostics
                    .push(rules::criterion_outside_section(self.source, line.number));
            }
            return;
        }
        if (self.role.requirements || self.role.criteria) && is_match(&ITEM_NEAR_MISS, &line.text) {
            self.plan.constructs.push(index);
            self.diagnostics
                .push(rules::item_near_miss(self.source, line.number));
        }
    }
}

/// An item line of this body: its key, its own text and its label.
struct Found<'t> {
    key: &'t str,
    text: &'t str,
    label: &'static str,
}

/// The item that `text` opens in a body of `role`, if any.
fn item_form<'t>(role: Role<'_>, text: &'t str) -> Option<Found<'t>> {
    if role.requirements
        && let Some(found) = captures(&FR_ITEM, text)
    {
        return Some(Found {
            key: group(&found, 1),
            text: group(&found, 2),
            label: REQUIREMENT_LABEL,
        });
    }
    if role.criteria
        && let Some(found) = captures(&SC_ITEM, text)
    {
        return Some(Found {
            key: group(&found, 1),
            text: group(&found, 2),
            label: CRITERION_LABEL,
        });
    }
    None
}

/// The unit of a requirement or criterion item, its relation trailers taken
/// off the end of its last line (#RELATION-TRAILERS).
fn requirement(
    key: &str,
    label: &str,
    mut draft: Draft,
    file: &str,
    first_line: u32,
    diagnostics: &mut Vec<Diagnostic>,
) -> ItemUnit {
    let trailers = draft
        .lines
        .last_mut()
        .map(take_trailers)
        .unwrap_or_default();
    let (skip, mut owner) = Owner::read(
        draft.lines.iter().map(String::as_str),
        file,
        first_line,
        true,
        diagnostics,
    );
    for line in &mut draft.lines[..skip] {
        line.clear();
    }
    owner.relations.extend(trailers);
    ItemUnit {
        head: UnitHead {
            id: key.to_string(),
            key: key.to_string(),
            kind: Some(UnitKind::Req),
            label: Some(label.to_string()),
            title: key.to_string(),
            attrs: BTreeMap::new(),
        },
        first: draft.first,
        last: draft.last,
        text: draft.lines.join("\n"),
        relations: owner.relations,
        status: owner.status,
    }
}

/// Cut the relation trailers off the end of `line`; a trailer whose address
/// breaks the address form stops the loop and stays text, with every
/// trailer before it. The relations keep the left-to-right order of their
/// trailers.
fn take_trailers(line: &mut String) -> Vec<Relation> {
    let mut relations = Vec::new();
    while let Some(found) = captures(&TRAILER, line.as_str()) {
        let Some(verb) = RelationVerb::parse(group(&found, 1)) else {
            break;
        };
        let target = group(&found, 2).to_string();
        if !is_match(&ADDRESS, &target) {
            break;
        }
        let start = found.get(0).map_or(line.len(), |whole| whole.start());
        line.truncate(start);
        relations.push(Relation { verb, target });
    }
    relations.reverse();
    relations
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
fn item_lines(lexed: &Lexed, first: usize, end: usize, text: &str, fences: bool) -> Draft {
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
            if fences
                && let Some(last) = line.fence_end.filter(|last| *last < end)
                && lexed.lines[cursor..=last]
                    .iter()
                    .all(|l| l.is_blank() || is_continuation(&l.text))
            {
                draft.lines.resize(cursor - first, String::new());
                draft.lines.extend(
                    lexed.lines[cursor..=last]
                        .iter()
                        .map(|l| strip_indent(&l.text).to_owned()),
                );
                draft.last = last;
                cursor = last + 1;
                continue;
            }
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
        let draft = item_lines(lexed, cursor, end, group(&found, 2), false);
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
        status: None,
    }
}
