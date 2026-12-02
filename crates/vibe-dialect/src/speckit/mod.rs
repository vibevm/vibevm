//! The edition `speckit/1.4` of the dialect `speckit` (PROP-083): the files
//! of a Spec Kit project read as lowered documents, lowered changes and
//! diagnostics. The edition owns its lexer; no other edition uses it
//! (PROP-081 #EDITION-ADDRESS-IMMUTABILITY).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#EDITION-IDENTITY");

pub mod lex;
pub mod rules;

#[cfg(test)]
mod lex_tests;
