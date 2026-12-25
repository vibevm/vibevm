#![deny(unsafe_code)]

mod editor_rows;
mod keymap_rows;
mod measuring_backend;
mod surface;
mod syntax_rows;

#[cfg(test)]
mod syntax_rows_tests;
mod tier1_tests;
mod tier2_release_tests;

mod w2_panes_gate;
