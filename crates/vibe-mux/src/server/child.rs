#![deny(unsafe_code)]
#[cfg(unix)]
use crate::daemon::unix::Pty;
#[cfg(windows)]
use crate::daemon::windows::Pty;
use crate::{
    daemon::{
        Session,
        spawn::{PaneContext, PtyCommandSpec},
    },
    protocol::*,
};
use std::{io, path::Path};

pub(super) struct Child {
    pub pty: Pty,
    pub applied: TermSize,
    pub target: TermSize,
}
impl Child {
    pub fn spawn(
        path: &Path,
        session: SessionId,
        pane: PaneId,
        mut spec: PtyCommandSpec,
        size: Size,
        history: usize,
    ) -> io::Result<Self> {
        let service = format!("{},{},{}", path.display(), std::process::id(), session.0);
        let pane = pane.to_string();
        spec.env.extend(
            PaneContext {
                service: &service,
                pane: &pane,
            }
            .environment(),
        );
        for prefix in ["VIBEMUX", "TMUX"] {
            spec.env.insert(prefix.into(), service.clone());
            spec.env.insert(format!("{prefix}_PANE"), pane.clone());
        }
        let cmd = spec.command();
        #[cfg(unix)]
        let pty = Pty::spawn(cmd, size.cols, size.rows, history)?;
        #[cfg(windows)]
        let pty = {
            let env = cmd
                .get_envs()
                .filter_map(|(k, v)| Some((k.to_str()?.to_owned(), v?.to_str()?.to_owned())))
                .collect();
            let line = std::iter::once(cmd.get_program())
                .chain(cmd.get_args())
                .map(|arg| quote(&arg.to_string_lossy()))
                .collect::<Vec<_>>()
                .join(" ");
            Pty::configured_with_env(
                Path::new(cmd.get_program()),
                &line,
                size.cols,
                size.rows,
                history,
                cmd.get_current_dir(),
                Default::default(),
                Some(&env),
            )?
        };
        let applied = TermSize::cells(size.cols, size.rows);
        Ok(Self {
            pty,
            applied,
            target: applied,
        })
    }
    pub fn input(&mut self, mut bytes: &[u8]) -> Result<(), String> {
        while !bytes.is_empty() {
            let n = self.pty.write(bytes).map_err(|e| e.to_string())?;
            if n == 0 {
                return Err("short PTY write".into());
            }
            bytes = &bytes[n..];
        }
        Ok(())
    }
}

#[cfg(windows)]
fn quote(arg: &str) -> String {
    let mut out = String::from("\"");
    let mut slashes = 0;
    for c in arg.chars() {
        if c == '\\' {
            slashes += 1;
            continue;
        }
        out.push_str(&"\\".repeat(if c == '"' { slashes * 2 + 1 } else { slashes }));
        slashes = 0;
        out.push(c);
    }
    out.push_str(&"\\".repeat(slashes * 2));
    out.push('"');
    out
}
