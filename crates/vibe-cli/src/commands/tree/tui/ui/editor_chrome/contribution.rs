#![deny(unsafe_code)]
//! Editors describe content; only the shell allocates and paints chrome.
use super::marks::Mark;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KeyTip {
    pub physical: char,
    pub ru: char,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RibbonItemKind {
    Button,
    Toggle,
    Menu,
    SplitButton,
    Gallery,
    Stepper,
}
#[derive(Clone, Debug)]
pub(crate) struct RibbonCommandSpec {
    /// Registry address, never an editor-local shortcut.
    pub action: &'static str,
    pub keytip: KeyTip,
    pub kind: RibbonItemKind,
    pub pressed: bool,
    pub disabled_reason: Option<String>,
}
#[derive(Clone, Debug)]
pub(crate) struct RibbonGroupSpec {
    pub label: String,
    pub commands: Vec<RibbonCommandSpec>,
}
#[derive(Clone, Debug)]
pub(crate) struct RibbonTabSpec {
    pub keytip: Option<KeyTip>,
    pub label: String,
    pub groups: Vec<RibbonGroupSpec>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ContextTabKind {
    Table,
    CodeBlock,
    Link,
    Other(&'static str),
}
pub(crate) mod status_id {
    pub const PATH: &str = "path";
    pub const LANGUAGE: &str = "language";
    pub const PROBLEMS: &str = "problems";
    pub const REVIEW: &str = "review";
    pub const BLAME_CARET: &str = "blame.caret";
    pub const CHANGELIST: &str = "changelist";
    pub const SPELL: &str = "spell";
}
pub(crate) mod drop_rank {
    pub const WIDTH: u8 = 1;
    pub const ENCODING: u8 = 2;
    pub const BLAME_CARET: u8 = 3;
    pub const CHANGELIST: u8 = 3;
    pub const SPELL: u8 = 4;
    pub const MODES: u8 = 5;
    pub const PATH: u8 = 6;
    pub const POSITION: u8 = 7;
    pub const REVIEW: u8 = NEVER;
    pub const NEVER: u8 = 255;
}
#[derive(Clone, Debug)]
pub(crate) struct StatusSegment {
    pub label: String,
    pub compact: Option<String>,
    pub id: &'static str,
    pub drop_rank: u8,
    pub action: Option<&'static str>,
}
#[derive(Clone, Debug)]
pub(crate) struct KeybarSlot {
    pub number: u8,
    pub action: &'static str,
    pub label: String,
}
#[derive(Clone, Debug)]
pub(crate) enum OutlineKind {
    Heading(u8),
    Element,
    Property,
    Symbol,
    Other(&'static str),
}
#[derive(Clone, Debug)]
pub(crate) struct OutlineNode {
    pub kind: OutlineKind,
    pub key: String,
    pub bytes: Range<usize>,
    pub label: String,
    pub lines: Range<usize>,
    pub children: Vec<OutlineNode>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RulerMarkerKind {
    ListBullet,
    ListText,
    TableColumn,
    ManualWrap,
    Indent,
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct RulerMarker {
    pub kind: RulerMarkerKind,
    pub column: u16,
    pub action: Option<&'static str>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WrapPolicy {
    Prose,
    Code { continuation_indent: u16 },
}
#[derive(Clone, Debug)]
pub(crate) struct ExtraLineMark {
    pub line: usize,
    pub bytes: Range<usize>,
    pub mark: Mark,
}
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CaretContext {
    pub line: usize,
    pub byte_column: usize,
    pub selection: bool,
}
#[derive(Clone, Debug)]
pub(crate) enum AnnotationSource {
    Commit,
    LocalHistory { label: String },
    External,
    Unsaved,
}
#[derive(Clone, Debug)]
pub(crate) struct LineAnnotation {
    pub source: AnnotationSource,
    pub date: String,
    pub author: String,
    pub age: u8,
    pub uncommitted: bool,
    pub latest: bool,
}
pub(crate) trait AnnotationProvider {
    fn annotation(&self, line: usize) -> Option<LineAnnotation>;
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MarkupVisibility {
    Hidden,
    AtCaret,
    Blocks,
    All,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum GutterLane {
    Sign,
    LineNumber,
    Checkbox,
    Change,
    Fold,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LaneSet {
    pub sign: bool,
    /// Zero disables numbers.
    pub line_number_digits: u16,
    pub checkbox: bool,
    pub change: bool,
    pub fold: bool,
    pub margin_comment: bool,
}
impl LaneSet {
    pub fn numbered(lines: usize) -> Self {
        Self {
            line_number_digits: (lines.max(1).ilog10() as u16 + 1).max(3),
            ..Self::default()
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct MarkupLevel {
    pub id: &'static str,
    pub label_en: &'static str,
    pub label_ru: &'static str,
    pub visibility: MarkupVisibility,
}
pub(crate) trait EditorShellContribution {
    fn tabs(&self) -> Vec<RibbonTabSpec> {
        Vec::new()
    }
    fn view_groups(&self) -> Vec<RibbonGroupSpec> {
        Vec::new()
    }
    fn file_groups(&self) -> Vec<RibbonGroupSpec> {
        Vec::new()
    }
    fn review_groups(&self) -> Vec<RibbonGroupSpec> {
        Vec::new()
    }
    fn context_tab(&self, _caret: CaretContext) -> Option<(ContextTabKind, RibbonTabSpec)> {
        None
    }
    fn status_segments(&self) -> Vec<StatusSegment> {
        Vec::new()
    }
    fn keybar_slots(&self) -> Vec<KeybarSlot> {
        Vec::new()
    }
    fn left_lanes(&self) -> LaneSet {
        LaneSet::default()
    }
    fn right_slot(&self, _theme: &crate::commands::tree::tui::theme::Theme) -> u16 {
        0
    }
    fn outline(&self) -> Vec<OutlineNode> {
        Vec::new()
    }
    fn ruler_markers(&self, _caret: CaretContext) -> Vec<RulerMarker> {
        Vec::new()
    }
    fn wrap_policy(&self) -> WrapPolicy;
    fn prose(&self) -> bool {
        matches!(self.wrap_policy(), WrapPolicy::Prose)
    }
    fn extra_marks(&self) -> Vec<ExtraLineMark> {
        Vec::new()
    }
    fn changes(&self) -> Option<&dyn super::change_lane::ChangeProvider> {
        None
    }
    fn annotations(&self) -> Option<&dyn AnnotationProvider> {
        None
    }
    fn panels(&self) -> Vec<super::panels::PanelProvider> {
        Vec::new()
    }
    fn markup_levels(&self) -> (Vec<MarkupLevel>, usize) {
        (
            vec![MarkupLevel {
                id: "all",
                label_en: "All",
                label_ru: "Всё",
                visibility: MarkupVisibility::All,
            }],
            0,
        )
    }
    fn code_block_groups(&self, _region_lang: &str) -> Vec<RibbonGroupSpec> {
        Vec::new()
    }
    fn region_start(&self) -> Option<usize> {
        None
    }
    fn declare_language(&mut self, _region_start_line: usize, _lang: &str) -> bool {
        false
    }
    fn telegram_meter(&self) -> Option<(usize, usize, usize)> {
        None
    }
    fn feed_problems(&self, _bus: &mut super::problems::ProblemBus) {}
    fn focus_region(&self, _caret: CaretContext) -> Option<Range<usize>> {
        None
    }
}

pub(crate) fn heading_at(nodes: &[OutlineNode], line: usize) -> Option<(usize, usize)> {
    let mut stack: Vec<_> = nodes.iter().rev().collect();
    let (mut current, mut count) = (0, 0);
    while let Some(node) = stack.pop() {
        if matches!(node.kind, OutlineKind::Heading(_)) {
            count += 1;
            if node.lines.contains(&line) {
                current = count;
            }
        }
        stack.extend(node.children.iter().rev());
    }
    (current > 0).then_some((current, count))
}

#[derive(Clone, Default)]
pub(crate) struct ReviewChrome {
    pub blame: u16,
    pub caret: Option<StatusSegment>,
    pub slot: Option<ratatui_core::layout::Rect>,
    pub rows: Vec<(u16, usize)>,
    pub digits: u16,
    pub segment: Option<StatusSegment>,
}
/// An empty base label denotes the document default (HEAD for tracked files).
pub(crate) fn review_status_segment(
    view_label: &str,
    base_label: &str,
    is_final: bool,
    lang: crate::commands::tg_i18n::UiLang,
) -> Option<StatusSegment> {
    if is_final && matches!(base_label, "" | "HEAD") {
        return None;
    }
    let view = if view_label.is_empty() {
        lang.tr("Review", "Правки")
    } else {
        view_label
    };
    Some(StatusSegment {
        id: status_id::REVIEW,
        drop_rank: drop_rank::REVIEW,
        label: if base_label.is_empty() {
            view.into()
        } else {
            format!("{view} · {base_label}")
        },
        compact: Some(if is_final { base_label } else { view }.into()),
        action: Some(if is_final {
            "action://vibe.editor.shell/review.show.review"
        } else {
            "action://vibe.editor.shell/review.show.final"
        }),
    })
}
