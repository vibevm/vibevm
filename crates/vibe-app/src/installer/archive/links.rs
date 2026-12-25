//! Compatibility mode selectors. Neither mode permits archive links.
#![deny(unsafe_code)]
use specmark::spec;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#installer-separation")]
pub enum LinkMode {
    /// Compatibility selector; links are refused.
    Symlink,
    /// Compatibility selector; links are refused.
    Copy,
}

impl LinkMode {
    /// Symbolic links where creating one needs no privilege, copies
    /// elsewhere (Windows).
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#installer-separation")]
    pub fn native() -> Self {
        if cfg!(unix) {
            Self::Symlink
        } else {
            Self::Copy
        }
    }
}
