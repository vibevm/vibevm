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
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum StatusDropOrder {
    Width,
    Encoding,
    Modes,
    Section,
    Position,
    Never,
}
#[derive(Clone, Debug)]
pub(crate) struct StatusSegment {
    pub label: String,
    pub compact: Option<String>,
    pub order: StatusDropOrder,
    pub action: Option<&'static str>,
}
#[derive(Clone, Debug)]
pub(crate) struct KeybarSlot {
    pub number: u8,
    pub action: &'static str,
    pub label: String,
}
#[derive(Clone, Debug)]
pub(crate) struct OutlineNode {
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
pub(crate) struct LineAnnotation {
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
    Blame,
    Checkbox,
    GitMark,
    Diagnostic,
    LineNumber,
    Fold,
    WrapCont,
}
/// Back to front; selection overrides nonprinting mark inversion on T0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum PaintLayer {
    Canvas,
    Page,
    Annotation,
    CurrentLine,
    Text,
    Marks,
    Diagnostics,
    Search,
    Selection,
    Caret,
    Overlay,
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
    /// Width inside the page, replacing prose padding.
    fn left_slot(&self) -> u16 {
        0
    }
    fn right_slot(&self) -> u16 {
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
    fn annotations(&self) -> Option<&dyn AnnotationProvider> {
        None
    }
    fn left_dock_width(&self) -> u16 {
        0
    }
    fn right_canvas_width(&self) -> u16 {
        0
    }
    fn bottom_slot_height(&self) -> u16 {
        0
    }
    fn markup_visibility(&self) -> Option<MarkupVisibility> {
        None
    }
    fn focus_region(&self, _caret: CaretContext) -> Option<Range<usize>> {
        None
    }
}
