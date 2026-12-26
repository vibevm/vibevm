#![deny(unsafe_code)]

//! The interactive `vibe prefs` settings TUI (PROP-041) — a **surface** over
//! PROP-040's data layer. It renders [`ResolvedPrefs`] and captures edits
//! through PROP-040's `inspect`/`get`/`list`/`set` (§1 `#surface-not-engine`);
//! it owns no preference logic, schema, or merge — those are PROP-040's. Built
//! from the PROP-037 component library (`ui::` facade) + the visual-language
//! [`Theme`](crate::commands::tree::tui::theme::Theme) (§1
//! `#built-on-tree-tui`): it composes the same components + glyph vocabulary as
//! the `vibe tree` TUI without re-inventing widgets.
//!
//! ## Shape
//!
//! The workspace shell drives the page registry ([`registry`]), the
//! built-in `vibe.tree.*` page declarations ([`settings`]), the settings-tree
//! widget ([`page_tree`]), the [`state::PrefsApp`] model, and the per-type
//! edit form (§4, [`form`]) rendered in the open page's pane. Each page's body
//! is built lazily on first open (§2 `#page-lazy-body`). The launch entry
//! lives in [`super`](crate::commands::prefs) (`vibe prefs ui`).
//!
//! ## rat-salsa 4.x
//!
//! The workspace shell hosts [`state::PrefsApp`]. The state owns the resolved
//! prefs + schema + context, the page
//! registry, the fold set + selection, the open page, and the built page
//! bodies.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-settings/PROP-041#overview");

pub mod catalogue;
pub mod dispatch;
pub mod form;
pub mod input;
pub mod lint;
pub mod page_tree;
pub mod registry;
pub mod render;
pub mod search;
pub mod settings;
pub mod state;

use ratatui_crossterm::crossterm::event::Event;

/// The rat-salsa application event. `PollCrossterm` turns every terminal event
/// into one of these via the `From` impl below; the settings TUI carries no
/// application-specific events — every action, form edits included, routes
/// through the `vibe.prefs` catalogue + keymap (§8 `#commands-are-actions`).
pub enum AppEvent {
    /// A raw crossterm terminal event.
    Event(Event),
}

impl From<Event> for AppEvent {
    fn from(value: Event) -> Self {
        AppEvent::Event(value)
    }
}

mod agents_activity;
#[cfg(test)]
mod agents_activity_tests;
mod agents_host_key;
mod agents_pages_state;
mod agents_render;
mod agents_render_more;
mod agents_security;
mod confirmation;
mod settings_agents_pages;
mod spot_pages;
mod spot_render;
mod start;
#[cfg(test)]
mod vis1a_ext_settings_frames;
#[cfg(test)]
mod vis1a_settings_frames;

#[cfg(test)]
mod w2_settings_syntax_tests;

#[cfg(test)]
mod terminal_keys_tests;
pub(crate) mod vibemux_pages;
pub(crate) mod vibemux_render;

#[cfg(test)]
pub(crate) mod vis2_settings_frames;
