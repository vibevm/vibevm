//! Snapshot-only layout and painting. Geometry is in terminal cells.
#![deny(unsafe_code)]
#![allow(dead_code)] // Components land before the first screen migration.

use super::super::theme::{Theme, Tier};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
};
use style::SystemStyle;
use unicode_width::UnicodeWidthStr;
use wrap::display;

pub(crate) mod activity;
pub(crate) mod cursor;
pub(crate) mod empty;
pub(crate) mod focus;
pub(crate) mod form;
pub(crate) mod hint_bar;
pub(crate) mod modal;
pub(crate) mod panel;
pub(crate) mod screen_frame;
pub(crate) mod style;
pub(crate) mod table;
#[cfg(test)]
mod tests;
pub(crate) mod wrap;

fn cells(n: usize) -> u16 {
    u16::try_from(n).unwrap_or(u16::MAX)
}
fn fill(area: Rect, style: Style, buf: &mut Buffer) {
    for p in area.intersection(buf.area).positions() {
        buf[p].reset();
        buf[p].set_style(style);
    }
}
fn separator(tier: Tier) -> &'static str {
    if tier == Tier::T0 { " | " } else { " · " }
}
