#![deny(unsafe_code)]
mod stack;
use super::{Theme, UiLang};
use crate::commands::tree::tui::{
    keymap_bridge,
    theme::Tier,
    ui::system::{
        activity::paint_loading,
        cursor::{CursorState, paint_row_bg},
        empty::EmptyState,
        hint_bar::{HintBar, HintEntry},
        modal::{Modal, ModalBlock, ModalKind, ModalSpec},
        panel::Panel,
        style::SystemStyle,
        wrap::truncate_tail,
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect, style::Style};
use ratatui_crossterm::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
pub(crate) use stack::Comparison;
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
};
use vibe_wt::{
    WtEnv,
    git_client::{LogRefKind, compare::*, load_log_refs, resolve_commit_ref},
};
mod dir_diff;
mod dir_diff_render;
mod rev_picker;
#[cfg(test)]
mod tests;
pub(crate) use dir_diff::{DirDiffAction, DirDiffModal, DirDiffSource};
pub(crate) use rev_picker::{RevPickerAction, RevPickerModal, RevPickerMode};

pub(super) fn current(app: &super::WorkspaceApp) -> Option<&Comparison> {
    use super::Screen;
    if app.file_edit_open() {
        return None;
    }
    match app.active {
        Screen::Files => Some(&app.files.comparison),
        Screen::Branches => Some(&app.branches.comparison),
        Screen::Log => Some(&app.log.comparison),
        _ => None,
    }
}
type Job<T> = Option<Receiver<Result<T, String>>>;
fn spawn<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Job<T> {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new().spawn(move || {
        let _ = tx.send(work());
    });
    Some(rx)
}
fn ready<T>(job: &mut Job<T>) -> Option<Result<T, String>> {
    let result = match job.as_ref()?.try_recv() {
        Ok(r) => r,
        Err(TryRecvError::Empty) => return None,
        Err(TryRecvError::Disconnected) => Err("I/O interrupted".into()),
    };
    *job = None;
    Some(result)
}
fn hint<'a>(key: &'a str, label: &'a str, priority: u8) -> HintEntry<'a> {
    HintEntry {
        key,
        label,
        priority,
        is_help: false,
    }
}
fn line(a: Rect, n: u16) -> Rect {
    Rect::new(a.x, a.y.saturating_add(n), a.width, 1).intersection(a)
}
fn text(a: Rect, value: &str, style: Style, t: &Theme, b: &mut Buffer) {
    if !a.is_empty() {
        b.set_string(
            a.x,
            a.y,
            truncate_tail(value, a.width.into(), t.tier()),
            style,
        );
    }
}
fn input(k: KeyEvent, s: &mut String) -> bool {
    match k.code {
        KeyCode::Backspace => {
            s.pop();
        }
        KeyCode::Char(c) if !c.is_control() && (k.modifiers - KeyModifiers::SHIFT).is_empty() => {
            s.push(c)
        }
        _ => return false,
    }
    true
}
