specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::*;
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in super::super) enum FileManagerMode {
    SinglePane,
    DualPane,
}
pub(in super::super) enum FileManagerAction {
    OpenProjectInTree(PathBuf),
    JumpToWorktree(PathBuf, PathBuf),
    OpenInDualFiles(PathBuf),
    LaunchAgentHere(PathBuf),
    RunExternalEditor(PathBuf),
    #[allow(dead_code)]
    EditFile(PathBuf, Option<usize>),
    #[allow(dead_code)]
    RequestTransfer(ops::TransferPlan),
    #[allow(dead_code)]
    RequestShellCmd(PathBuf, String),
    RequestFsOp(FsOp),
    Notify(String),
    OpenSearchEverywhere,
    Quit,
}
pub(super) enum Modal {
    None,
    Filter,
    Chord,
    Menu(usize, usize, Vec<PathBuf>),
    Name { kind: u8, text: String },
    Danger(Vec<PathBuf>, DangerModalState),
    Loading(Receiver<anyhow::Result<viewer::Viewer>>),
    Archive(viewer::viewer_archive::ArchiveBrowser),
    Find(viewer::viewer_find::FindFileModal),
    Viewer(viewer::Viewer),
    Diff(viewer::viewer_diff::DiffViewer),
}
