#![deny(unsafe_code)]
use super::FileManagerWidget;
use std::path::Path;
fn path_text(root: &Path, path: &Path, relative: bool) -> Option<String> {
    let path = if relative {
        path.strip_prefix(root).ok()?
    } else {
        path
    };
    path.to_str().map(str::to_owned)
}
impl FileManagerWidget {
    pub(super) fn copy_path(&mut self, relative: bool) {
        let Some((path, _)) = self.panes[self.focus].selected() else {
            return;
        };
        self.status = path_text(self.active_root(), path, relative)
            .and_then(|s| super::super::clipboard::write(&s).ok())
            .map(|r| r.label(self.lang))
            .unwrap_or_else(|| {
                self.lang
                    .tr("Cannot copy path", "Не удалось скопировать путь")
                    .into()
            });
    }
}
#[test]
fn paths() {
    let root = std::env::temp_dir();
    let path = root.join("test.txt");
    assert_eq!(path_text(&root, &path, true).as_deref(), Some("test.txt"));
    assert_eq!(path_text(&root, &path, false).as_deref(), path.to_str());
}
