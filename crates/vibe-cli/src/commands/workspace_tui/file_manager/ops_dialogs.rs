specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::*;
use ratatui_crossterm::crossterm::event::KeyCode as K;
pub(crate) struct SingleLinePrompt(pub String, String);
impl SingleLinePrompt {
    pub fn new(text: String) -> Self {
        Self(text, String::new())
    }
    pub fn value(&self) -> String {
        format!("{}{}", self.0, self.1)
    }
    pub fn display(&self) -> String {
        format!("{}|{}", self.0, self.1)
    }
    pub fn edit(&mut self, key: K) {
        let Self(a, b) = self;
        match key {
            K::Left => {
                if let Some(c) = a.pop() {
                    b.insert(0, c)
                }
            }
            K::Right if !b.is_empty() => a.push(b.remove(0)),
            K::Home => {
                b.insert_str(0, a);
                a.clear();
            }
            K::End => {
                a.push_str(b);
                b.clear();
            }
            K::Backspace => {
                a.pop();
            }
            K::Delete if !b.is_empty() => {
                b.remove(0);
            }
            K::Char(c) if !c.is_control() => a.push(c),
            _ => (),
        }
    }
}
pub(crate) struct CopyMoveDialog(pub TransferKind, pub SingleLinePrompt);
impl CopyMoveDialog {
    pub fn plan(self, src: Vec<PathBuf>, cwd: &Path) -> Result<TransferPlan> {
        let text = self.1.value();
        ensure!(!text.is_empty(), "Missing destination");
        let dst = cwd.join(text);
        let targets = if dst
            .symlink_metadata()
            .is_ok_and(|m| m.is_dir() && !is_symlink_or_junction(&m))
        {
            src.iter()
                .map(|s| Ok(dst.join(s.file_name().context("missing name")?)))
                .collect::<Result<_>>()?
        } else {
            vec![dst]
        };
        Ok(TransferPlan(self.0, src, targets))
    }
}
pub(crate) struct ConflictModal;
impl ConflictModal {
    pub const LABELS: &str = "F1 Overwrite  F2 Skip  F3 Overwrite all  F4 Skip all  Esc Abort";
    pub fn choice(key: K) -> Option<ConflictChoice> {
        use ConflictChoice::*;
        match key {
            K::Esc => Some(Abort),
            K::F(n @ 1..=5) => {
                Some([Overwrite, Skip, OverwriteAll, SkipAll, Abort][usize::from(n - 1)])
            }
            _ => None,
        }
    }
}
