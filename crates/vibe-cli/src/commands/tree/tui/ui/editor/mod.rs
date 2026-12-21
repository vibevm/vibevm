#![deny(unsafe_code)]

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#components");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EditDelta {
    pub(crate) start_line: usize,
    pub(crate) old_end_line: usize,
    pub(crate) new_end_line: usize,
    pub(crate) char_start: usize,
    pub(crate) old_char_len: usize,
    pub(crate) new_char_len: usize,
}

#[allow(dead_code)]
pub(crate) mod anchors;
#[allow(dead_code)]
pub(crate) mod anchors_l2_l3;
#[allow(dead_code)]
pub(crate) mod anchors_store;
#[cfg(test)]
mod anchors_tests;
#[allow(dead_code)]
pub(crate) mod clipboard;
#[allow(dead_code)]
pub(crate) mod command;
#[allow(dead_code)]
pub(crate) mod decorations;
#[allow(dead_code)]
pub(crate) mod document;
#[allow(dead_code)]
pub(crate) mod encoding;
#[allow(dead_code)]
pub(crate) mod gutter;
#[allow(dead_code)]
pub(crate) mod keymap;
#[allow(dead_code)]
pub(crate) mod layout_cache;
#[allow(dead_code)]
pub(crate) mod line_map;
#[allow(dead_code)]
pub(crate) mod line_map_service;
#[cfg(test)]
mod line_map_tests;
#[allow(dead_code)]
pub(crate) mod minimap;
#[allow(dead_code)]
pub(crate) mod nav_stack;
#[allow(dead_code)]
pub(crate) mod projection;
#[allow(dead_code)]
pub(crate) mod review_projection;
#[allow(dead_code)]
pub(crate) mod right_margin;
#[allow(dead_code)]
pub(crate) mod search;
#[allow(dead_code)]
pub(crate) mod search_bar;
#[allow(dead_code)]
pub(crate) mod selection;
pub(crate) mod syntax;
#[allow(dead_code)]
pub(crate) mod undo;
#[allow(dead_code)]
pub(crate) mod wrap;

mod clicks;
#[allow(dead_code)]
pub(crate) mod render;
#[allow(dead_code)]
pub(crate) mod widget;
mod widget_display;
mod widget_page;

#[allow(unused_imports)]
pub(crate) use self::{
    clipboard::{ClipboardBridge, ClipboardMode},
    command::{EditorCommand, EditorPosition},
    decorations::{
        DecorationAction, DecorationKind, DecorationProvider, DecorationRegistry, DecorationSpan,
        DiagnosticSeverity, RevealPolicy,
    },
    document::{
        DeletePreflight, HistoryEvent, HistoryOpKind, HistorySink, NoopHistorySink,
        PreDeleteReport, TextDocument,
    },
    encoding::{EncodeError, EncodingInfo, Eol, OpenClass},
    gutter::{GutterProvider, LineNumberGutter, LineNumberMode},
    keymap::{KeyStroke, Keymap},
    layout_cache::LineLayoutCache,
    line_map::{CompareBase, LineMap, LineMapHunk, LineMapHunkKind, LineMapKey, LineMapStatus},
    line_map_service::{LineMapRequest, LineMapService},
    minimap::{
        MinimapCapabilities, MinimapConfig, MinimapProvider, MinimapStyle, MinimapWidth,
        effective_minimap_style,
    },
    nav_stack::{
        AnchoredNavLocation, EditLocationStack, NavLocation, NavResolution, NavigationStack,
        ResolvedNav,
    },
    projection::{
        EditPolicy, FillerMapProjection, IdentityProjection, VirtualInsert, VirtualRow,
        VirtualRowProjection,
    },
    render::BlockRowRenderer,
    review_projection::{
        ReviewProjection, ReviewProjectionBuilder, ReviewViewMode, base_line_number_digits,
    },
    right_margin::{MarginMarker, OverviewRulerMargin, RightMarginMode, RightMarginProvider},
    search::SearchOptions,
    search_bar::{SearchBarView, render_search_bar},
    selection::{Selection, SelectionSet},
    widget::{EditorAction, TextEditorWidget},
    wrap::WrapMode,
};

#[cfg(test)]
mod bench_tests;
#[cfg(test)]
#[path = "embed_proof.rs"]
mod embed_proof;

#[cfg(test)]
#[path = "w4_core_tests.rs"]
mod w4_core_tests;

#[cfg(test)]
#[path = "w5_hooks_tests.rs"]
mod w5_hooks_tests;

#[cfg(test)]
#[path = "w6_engine_tests.rs"]
mod w6_engine_tests;

mod page_scroll;
#[cfg(test)]
mod page_tests;
mod widget_navigation;
