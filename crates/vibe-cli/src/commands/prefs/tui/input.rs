#![deny(unsafe_code)]

//! Key handling for the settings TUI (PROP-041 §3 `#tree-widget`, §4
//! `#edit-form`, §5 `#provenance-view`, §6 `#validation-feedback`,
//! `#lint-all`, §7 `#settings-search`, §8 `#commands-are-actions`,
//! `#modal-stack`). The tree-nav keys (↑/↓ move, ←/→ fold, Enter open, q quit)
//! act at the base screen. When a page is open, the form captures input: ↑/↓
//! move field focus, Space/Enter toggle/select, Tab cycles the write-layer,
//! typing edits a focused text field, `a` applies, `r` resets, `F6` toggles the
//! provenance view, `x` clears the focused field at the write-layer (from the
//! provenance view), `c` opens the check-all-layers modal, `/` or `F1` opens
//! Search Everywhere, Esc pops the modal stack (provenance first, then the
//! page). The lint + search overlays, when open, capture all input.
//!
//! ## Base-mode routing (PROP-037 §5.1, §13.3 `#as-keymap`)
//!
//! At the base screen the flow mirrors the `vibe tree` TUI:
//! 1. **F1** opens Search Everywhere (a direct opener; `/` is bound in the
//!    catalogue and resolved by the keymap).
//! 2. **Keymap resolution** — convert the event to a `vibe_actions::Key` and
//!    `resolve` against the `vibe.prefs` keymap built from [`super::catalogue`].
//!    On `Found(addr)` the shared [`super::dispatch::dispatch_by_addr`] applies
//!    the effect (the same function the Search Everywhere ACTIONS provider
//!    uses).
//! 3. **Direct tree-nav** — arrows pan, `←`/`→`/Space fold, `Esc` quits. These
//!    are navigation keys (exempt from the action catalogue, PROP-037 §5.3).
//!
//! Mirrors the `vibe tree` TUI's structure over [`PrefsApp`]. The resize
//! repaint is handled first so the display never garbles (the same lesson the
//! tree TUI records).

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-settings/PROP-041#tree-widget");

use anyhow::Result;
use rat_salsa::Control;
use rat_widget::event::ct_event;
use ratatui_crossterm::crossterm::event::{Event, KeyCode, KeyEventKind};
use vibe_actions::Match;

use crate::commands::tree::tui::keymap_bridge;

use super::catalogue;
use super::dispatch;
use super::form::control::FieldControl;
use super::search::SearchState;
use super::state::PrefsApp;

/// Handle one terminal event, returning the rat-salsa control-flow verdict.
pub fn handle(event: &Event, app: &mut PrefsApp) -> Result<Control<super::AppEvent>> {
    // A terminal resize must repaint the whole surface (rat-salsa never
    // auto-repaints on resize — the tree TUI records this lesson).
    if let Event::Resize(..) = event {
        return Ok(Control::Changed);
    }

    // The Search Everywhere window captures input while open (PROP-041 §7
    // #settings-search) — checked first so it overlays the lint modal + the form.
    if app.danger.is_some() {
        if let Event::Key(k) = event
            && k.kind == KeyEventKind::Press
        {
            app.danger_key(*k);
        }
        return Ok(Control::Changed);
    }
    if app.unsaved_choice().is_some() {
        if let Event::Key(k) = event
            && k.kind == KeyEventKind::Press
        {
            return Ok(app.dialog_key(k.code));
        }
        return Ok(Control::Unchanged);
    }
    if app.search.is_none()
        && app.lint.is_none()
        && let Event::Key(k) = event
        && k.kind == KeyEventKind::Press
        && let Some(control) = app.mux_key(*k)
    {
        return Ok(control);
    }
    if app.search.is_none()
        && app.lint.is_none()
        && let Some(control) = app.agent_input(event)
    {
        return Ok(control);
    }
    if (!app.form_focused || app.inventory.is_some())
        && is_press_fkey(event, 5)
        && app.lint.is_none()
        && app.search.is_none()
    {
        app.open_lint();
        return Ok(Control::Changed);
    }
    if app.search.is_some() {
        return Ok(handle_search(event, app));
    }

    // The lint modal captures all input when open (PROP-041 §6 #lint-all) —
    // checked before the form so it overlays the page pane.
    if app.lint.is_some() {
        return Ok(handle_lint(event, app));
    }

    if app.form_focused
        && app.mux_page().is_some()
        && app.has_unsaved_changes()
        && (is_press_fkey(event, 1) || matches!(event,Event::Key(k) if k.code==KeyCode::Char('/')))
    {
        return Ok(app.request_leave(false));
    }
    if is_press_fkey(event, 7) {
        if !app.has_unsaved_changes() {
            app.open_search();
        }
        return Ok(Control::Changed);
    }
    if is_press_fkey(event, 10) {
        return Ok(app.request_leave(true));
    }
    // When a page is open, the form captures input (PROP-041 §4).
    if app.form_focused && app.form.is_some() {
        let result = handle_form(event, app);
        app.refresh_appearance();
        return Ok(result);
    }

    // F1 opens Search Everywhere (the tree-TUI-aligned entry point; `/` is
    // bound in the catalogue and resolved by the keymap below).
    if is_press_fkey(event, 1) {
        app.open_search();
        return Ok(Control::Changed);
    }

    // Keymap resolution (PROP-041 §8 #commands-are-actions, PROP-037 §13.3):
    // convert the event to a Key and ask the vibe.prefs keymap which action it
    // means. On Found, dispatch by address through the shared path the Search
    // Everywhere ACTIONS provider uses; on NoMatch / NeedMoreChords, fall
    // through to the direct tree-nav keys below.
    if let Some(key) = keymap_bridge::event_to_key(event) {
        let km = catalogue::build_keymap();
        match km.resolve(std::slice::from_ref(&key), |addr| {
            dispatch::enabled_in_base(app, addr)
        }) {
            Match::Found(addr, _) => return Ok(dispatch::dispatch_by_addr(app, &addr)),
            Match::NoMatch | Match::NeedMoreChords => {}
        }
    }

    // Direct tree-nav keys — always handled here so navigation is instant and
    // unaffected by the resolver's enablement gate (PROP-037 §5.3). These are
    // the keys the keymap does not own (arrows, fold, Esc-quit).
    let control = match event {
        ct_event!(keycode press Up) => {
            app.move_up();
            app.preview_leaf();
            Control::Changed
        }
        ct_event!(keycode press Down) => {
            app.move_down();
            app.preview_leaf();
            Control::Changed
        }
        ct_event!(keycode press Enter)
        | ct_event!(keycode press Tab)
        | ct_event!(keycode press BackTab) => {
            app.open_selected();
            Control::Changed
        }
        ct_event!(keycode press Right) if app.selected_row().is_some_and(|r| r.is_openable()) => {
            app.open_selected();
            Control::Changed
        }
        ct_event!(keycode press Left) | ct_event!(keycode press Right) => {
            app.toggle_fold_selected();
            Control::Changed
        }
        ct_event!(key press ' ') => {
            app.toggle_fold_selected();
            Control::Changed
        }
        ct_event!(keycode press Esc) => Control::Quit,
        _ => Control::Continue,
    };
    Ok(control)
}

/// The lint-modal handler (PROP-041 §6 `#lint-all`). `↑`/`↓` move the
/// selection, `Enter` jumps to the owning page + focuses the offending field,
/// `Esc` closes the modal. Every other key is swallowed (`Unchanged`) so the
/// modal is modal.
fn handle_lint(event: &Event, app: &mut PrefsApp) -> Control<super::AppEvent> {
    let Event::Key(k) = event else {
        return Control::Unchanged;
    };
    if k.kind != KeyEventKind::Press {
        return Control::Unchanged;
    }
    match k.code {
        KeyCode::Esc => {
            app.close_lint();
            Control::Changed
        }
        KeyCode::Up => {
            app.lint_up();
            Control::Changed
        }
        KeyCode::Down => {
            app.lint_down();
            Control::Changed
        }
        KeyCode::Enter => {
            app.lint_jump_to_selected();
            Control::Changed
        }
        _ => Control::Unchanged,
    }
}

/// The captive form handler (PROP-041 §4 `#edit-form`, §5 `#provenance-view`,
/// §6 `#lint-all`). Routes the terminal event to the open form's field model.
/// `↑`/`↓` move field focus; `Space`/`Enter` toggle a bool / cycle a selection;
/// `Tab` cycles the write-layer; printable chars + `Backspace` edit a focused
/// text field; `F6` toggles the provenance view; `x` clears the focused field at
/// the write-layer (from the provenance view); `c` opens the lint modal; `a`
/// applies the form; `r` resets; `Esc` closes the page (back to the tree).
fn handle_form(event: &Event, app: &mut PrefsApp) -> Control<super::AppEvent> {
    let Event::Key(k) = event else {
        return Control::Unchanged;
    };
    if k.kind != KeyEventKind::Press {
        return Control::Unchanged;
    }

    if k.modifiers
        .contains(ratatui_crossterm::crossterm::event::KeyModifiers::CONTROL)
    {
        match k.code {
            KeyCode::Char('s' | 'S') => {
                app.save();
                return Control::Changed;
            }
            KeyCode::Char('l' | 'L') => {
                if let Some(form) = app.form.as_mut() {
                    form.cycle_write_layer();
                }
                return Control::Changed;
            }
            _ => return Control::Unchanged,
        }
    }
    if app.has_unsaved_changes()
        && (is_press_fkey(event, 1) || matches!(k.code, KeyCode::Char('/')) && !app.captures_keys())
    {
        app.flash = Some(
            app.lang
                .tr(
                    "Save or reset changes first",
                    "Сначала сохраните или сбросьте изменения",
                )
                .into(),
        );
        return Control::Changed;
    }
    if is_press_fkey(event, 2) {
        app.save();
        return Control::Changed;
    }
    if is_press_fkey(event, 3) {
        app.confirm(false);
        return Control::Changed;
    }
    if is_press_fkey(event, 5) {
        if let Some(f) = &mut app.form {
            f.cycle_write_layer();
        }
        return Control::Changed;
    }
    // `c` opens the lint modal — handled before borrowing the form so `app.lint`
    // can be set without a borrow conflict (PROP-041 §6 #lint-all).
    if matches!(k.code, KeyCode::Char('c') | KeyCode::Char('C'))
        && !app
            .form
            .as_ref()
            .and_then(|f| f.focused_field())
            .is_some_and(|f| f.control.is_text())
    {
        app.open_lint();
        return Control::Changed;
    }
    // F1 opens Search Everywhere over the form (PROP-041 §7 #settings-search).
    if is_press_fkey(event, 1) {
        app.open_search();
        return Control::Changed;
    }

    // Pull the form out so we can move / type / apply without nested borrows of
    // `app`. The schema (for `apply`'s diff) + prefs (for `reset`/`clear`) stay
    // on `app`.
    let Some(form) = app.form.as_mut() else {
        return Control::Unchanged;
    };
    // Whether the focused field is a text field — captured before the match so
    // apply/reset/typing can gate on it without re-borrowing the form.
    let focused_is_text = form
        .focused_field()
        .map(|f| f.control.is_text())
        .unwrap_or(false);
    match k.code {
        // Modal-stack pop (PROP-041 §8 #modal-stack): if the provenance view is
        // open, Esc closes it first; otherwise Esc closes the page. The flag is
        // copied to a local so the `form` borrow ends before `app.close_page()`
        // takes `&mut app` on the else branch (NLL — `form` is not touched on
        // that path after the read).
        KeyCode::Esc => {
            let provenance_open = form.provenance_open;
            if provenance_open {
                form.provenance_open = false;
            } else {
                return app.request_leave(false);
            }
            Control::Changed
        }
        // `/` opens Search Everywhere — but not when typing into a text field
        // (PROP-041 §7 #settings-search). On this path `form` is not touched
        // inside the arm, so the borrow has ended and `app.open_search()` is
        // free to run.
        KeyCode::Char('/') if !focused_is_text => {
            app.open_search();
            Control::Changed
        }
        // Field focus (↑/↓) — always active.
        KeyCode::Char('m' | 'M') if !focused_is_text && !form.provenance_open => {
            if app.apply_appearance_match() {
                Control::Changed
            } else {
                Control::Unchanged
            }
        }
        KeyCode::Up | KeyCode::Down if super::form::appearance::Page::of(form).is_some() => {
            // Vertical navigation stops at list boundaries; horizontal keys cycle.
            if let FieldControl::Selection(selection) = &mut form.fields[0].control {
                let options = selection.options();
                let current = selection.selected_option();
                if k.code == KeyCode::Up {
                    if options.first().is_some_and(|o| o != current) {
                        selection.cycle_prev();
                    }
                } else if options.last().is_some_and(|o| o != current) {
                    selection.cycle_next();
                }
            }
            Control::Changed
        }
        KeyCode::Up => {
            form.move_up();
            Control::Changed
        }
        KeyCode::Down => {
            form.move_down();
            Control::Changed
        }
        // Tab cycles the write-layer (never types).
        KeyCode::Tab | KeyCode::BackTab => app.request_leave(false),
        KeyCode::Char('q' | 'Q') if !focused_is_text => app.request_leave(true),
        KeyCode::Char('l' | 'L') if !focused_is_text => {
            form.cycle_write_layer();
            Control::Changed
        }
        // F6 also works while typing. Keep the standalone ? alias off text fields.
        KeyCode::F(6) if k.modifiers.is_empty() => {
            form.toggle_provenance();
            Control::Changed
        }
        KeyCode::Char('p' | '?')
            if !focused_is_text && (k.code == KeyCode::Char('?') || k.modifiers.is_empty()) =>
        {
            form.toggle_provenance();
            Control::Changed
        }
        // `x` clears the focused field's value at the write-layer (PROP-041 §5
        // #provenance-edit — "clear L3 to fall back to L2"). Only active when the
        // provenance view is open; the clear-this-layer affordance is in that view.
        KeyCode::Char('x') | KeyCode::Char('X') if form.provenance_open && !focused_is_text => {
            app.confirm(true);
            Control::Changed
        }
        KeyCode::Left | KeyCode::Right if !focused_is_text => {
            if let Some(field) = form.focused_field_mut() {
                if k.code == KeyCode::Left {
                    field.control.step_prev();
                } else {
                    field.control.step_next();
                }
            }
            Control::Changed
        }
        // Space/Enter: toggle a bool / cycle a selection / no-op on text.
        KeyCode::Char(' ') | KeyCode::Enter if !focused_is_text => {
            if let Some(field) = form.focused_field_mut() {
                field.control.activate();
            }
            Control::Changed
        }
        // Typing into a focused text field.
        KeyCode::Backspace if focused_is_text => {
            if let Some(FieldControl::Text { field, .. }) =
                form.focused_field_mut().map(|f| &mut f.control)
            {
                field.backspace();
            }
            Control::Changed
        }
        KeyCode::Char(c) if focused_is_text => {
            if let Some(FieldControl::Text { field, .. }) =
                form.focused_field_mut().map(|f| &mut f.control)
            {
                field.type_char(c);
            }
            Control::Changed
        }
        // Apply (a) / Reset (r) — only when NOT typing (a focused text field
        // swallows alphanumerics above). Reachable by moving focus to a
        // toggle/selection field first. `form` borrows `app.form`; `app.schema`
        // + `app.prefs` are disjoint fields, so they borrow cleanly alongside.
        // Apply is gated on `has_blocking_error` (§6 #validation-feedback) — a
        // field in error reports why and does not persist.
        KeyCode::Char('a') | KeyCode::Char('A') if !focused_is_text => {
            app.save();
            Control::Changed
        }
        KeyCode::Char('r') | KeyCode::Char('R') if !focused_is_text => {
            app.confirm(false);
            Control::Changed
        }
        _ => Control::Unchanged,
    }
}

/// The captive Search Everywhere handler (PROP-041 §7 `#settings-search`):
/// typing filters, Up/Down move the selection, `Tab`/`Shift+Tab` cycle the
/// category tabs, `Enter` confirms the selection (opens the owning page focused
/// on the field, or runs the selected action), `Esc` closes.
fn handle_search(event: &Event, app: &mut PrefsApp) -> Control<super::AppEvent> {
    let Event::Key(k) = event else {
        return Control::Unchanged;
    };
    if k.kind != KeyEventKind::Press {
        return Control::Unchanged;
    }
    match k.code {
        KeyCode::Esc => {
            app.close_search();
            Control::Changed
        }
        KeyCode::Enter => super::search::confirm(app),
        KeyCode::Up => with_search(app, |s| s.select_up()),
        KeyCode::Down => with_search(app, |s| s.select_down()),
        KeyCode::Tab => with_search(app, |s| s.next_tab()),
        KeyCode::BackTab => with_search(app, |s| s.prev_tab()),
        KeyCode::Backspace => with_search(app, |s| s.backspace()),
        KeyCode::Char(c) => with_search(app, move |s| s.type_char(c)),
        _ => Control::Unchanged,
    }
}

/// Run a mutation on the open search window and request a repaint.
fn with_search(app: &mut PrefsApp, f: impl FnOnce(&mut SearchState)) -> Control<super::AppEvent> {
    if let Some(state) = app.search.as_mut() {
        f(state);
    }
    Control::Changed
}

/// True for an `F<n>` key-press event (mirrors the tree TUI's helper).
fn is_press_fkey(event: &Event, n: u8) -> bool {
    matches!(event, Event::Key(k) if k.code == KeyCode::F(n) && k.kind == KeyEventKind::Press)
}

#[cfg(test)]
#[path = "input_tests.rs"]
mod tests;
