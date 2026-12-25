//! Executable names owned by a VVM instance on this platform.

/// The `vibe` binary's file name on this platform.
pub const BINARY_NAME: &str = if cfg!(windows) { "vibe.exe" } else { "vibe" };
/// The worktree frontend bundled with vibevm.
pub const VWT_BINARY_NAME: &str = if cfg!(windows) { "vwt.exe" } else { "vwt" };

/// The companion `vibe-index` binary's file name on this platform.
pub const INDEX_BINARY_NAME: &str = if cfg!(windows) {
    "vibe-index.exe"
} else {
    "vibe-index"
};
/// Private companion for user-application launch points, kept beside `vibe`.
pub const APP_PROXY_BINARY_NAME: &str = if cfg!(windows) {
    "vibe-app-proxy.exe"
} else {
    "vibe-app-proxy"
};

/// Optional terminal multiplexer.
pub const VIBEMUX_BINARY_NAME: &str = if cfg!(windows) {
    "vibemux.exe"
} else {
    "vibemux"
};

/// The JSON document store executable on this platform.
pub const JSONSLUG_BINARY_NAME: &str = if cfg!(windows) {
    "jsonslug.exe"
} else {
    "jsonslug"
};

pub(in crate::commands::vvm) fn component_basename(
    name: &vibe_publish::release_manifest::DistributionComponentName,
) -> &'static str {
    use vibe_publish::release_manifest::DistributionComponentName::*;
    match name {
        Vibemux => VIBEMUX_BINARY_NAME,
        Jsonslug => JSONSLUG_BINARY_NAME,
        Vibe => BINARY_NAME,
        VibeIndex => INDEX_BINARY_NAME,
        VibeAppProxy => APP_PROXY_BINARY_NAME,
        Vwt => VWT_BINARY_NAME,
    }
}
