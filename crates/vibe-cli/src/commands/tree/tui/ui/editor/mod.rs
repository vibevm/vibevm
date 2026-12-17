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
pub(crate) mod projection;
#[allow(dead_code)]
pub(crate) mod right_margin;
#[allow(dead_code)]
pub(crate) mod selection;
#[allow(dead_code)]
pub(crate) mod undo;
#[allow(dead_code)]
pub(crate) mod wrap;
