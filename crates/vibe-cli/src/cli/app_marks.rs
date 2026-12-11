specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-065#display");

/// The mark of `vibe app mark` (PROP-065 `#uninstall-tree`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum MarkArg {
    Manual,
    Auto,
}

/// The icon slot `vibe app icon --prefer` takes when it has a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum IconPreference {
    Png,
    Svg,
    Symbolic,
    Ico,
    Icns,
}

impl IconPreference {
    /// The slot name the icon documents use.
    pub fn slot(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Svg => "svg",
            Self::Symbolic => "symbolic",
            Self::Ico => "ico",
            Self::Icns => "icns",
        }
    }
}

/// Which ordered pinned list `vibe app pin` and `unpin` mean
/// (PROP-059 `#launcher-catalog`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum PinArg {
    Taskbar,
    Favorites,
}
