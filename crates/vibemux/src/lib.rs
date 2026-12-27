#![deny(unsafe_code)]

pub mod compositor;
pub mod input;
pub mod output;
pub mod services;
pub mod shell;

#[cfg(test)]
mod prefs_test;
