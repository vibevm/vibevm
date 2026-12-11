use super::*;

pub(super) fn doc_env(
    ctx: &output::Context,
    settings: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
    self_loc: Option<&commands::vvm::SelfLocation>,
) -> commands::doc::DocEnv {
    // The documentation library reads no ambient environment of
    // its own: the settings dir, the operator's home, the temp
    // root, the tree and the running binary are resolved HERE and
    // travel down as data (PROP-057 ##PIPE-EXAMPLE-RUNNER).
    commands::doc::DocEnv {
        progress: ctx.progress(),
        settings,
        home,
        temp: std::env::temp_dir(),
        cwd: std::env::current_dir().ok(),
        current_exe: std::env::current_exe().ok(),
        pid: std::process::id(),
        // The reader's shell is kept in the VVM store, so the
        // root is the one `vibe self` resolves — the running
        // version's own when managed, else the install base.
        install_root: commands::vvm::resolve_root(
            self_loc.map(|l| l.root.clone()),
            read_env_opt(commands::vvm::VIBEVM_INSTALL_ROOT_ENV).map(PathBuf::from),
            dirs::home_dir(),
        ),
        unattended: ctx.is_unattended(),
        json: ctx.is_json(),
    }
}
