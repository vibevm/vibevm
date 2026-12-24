#![deny(unsafe_code)]
pub mod file;
pub mod index;
pub mod osc8_pr;
pub mod routing;
pub mod safety;
pub mod unc;
pub mod url;
pub use index as scanner;
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Web(String),
    Mail(String),
    File(file::Location),
}
