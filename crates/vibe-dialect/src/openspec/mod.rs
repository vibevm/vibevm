//! The edition `openspec/2.2` of the dialect `openspec` (PROP-082): the
//! files of an OpenSpec directory read into lowered documents, lowered
//! changes and diagnostics. The module owns its lexer; no other edition
//! uses it (PROP-081 EDITION-ADDRESS-IMMUTABILITY).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#EDITION-IDENTITY");

pub mod lex;

#[cfg(test)]
mod lex_tests;
