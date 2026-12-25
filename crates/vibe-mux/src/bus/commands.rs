//! Command-local switch grammars: notably -p, -s, -l and -L have no global arity.
#[derive(Debug, PartialEq, Eq)]
pub struct CommandSpec {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub switches: &'static str,
    pub values: &'static str,
}

macro_rules! commands {
    ($($name:literal $([$($alias:literal),*])? : $flags:literal, $values:literal;)*) => {
        pub static COMMANDS: &[CommandSpec] = &[$(CommandSpec {
            name: $name, aliases: &[$($($alias),*)?], switches: $flags, values: $values,
        }),*];
    };
}

commands! {
    "new-session" ["new"]: "AdDEPX", "cefFnstxy";
    "attach-session" ["attach"]: "dErx", "cft";
    "detach-client" ["detach"]: "aP", "Est";
    "kill-session": "aC", "t";
    "kill-server": "", "";
    "has-session" ["has"]: "", "t";
    "list-sessions" ["ls"]: "r", "FfO";
    "rename-session" ["rename"]: "", "t";
    "switch-client" ["switchc"]: "ElnprZ", "cTt";
    "list-clients" ["lsc"]: "r", "FfOt";
    "refresh-client" ["refresh"]: "cDlLRSU", "ABCft";
    "start-server" ["start"]: "", "";

    "new-window" ["neww"]: "abdkPS", "ceFnt";
    "kill-window" ["killw"]: "a", "t";
    "list-windows" ["lsw"]: "ar", "FfOt";
    "select-window" ["selectw"]: "lnpT", "t";
    "next-window" ["next"]: "a", "t";
    "previous-window" ["prev"]: "a", "t";
    "last-window" ["last"]: "", "t";
    "rename-window" ["renamew"]: "", "t";
    "move-window" ["movew"]: "abdkr", "st";
    "swap-window" ["swapw"]: "d", "st";
    "resize-window" ["resizew"]: "aADLRU", "txy";
    "select-layout" ["selectl"]: "Enop", "t";

    "split-window" ["splitw"]: "bdfhIvPZ", "ceFlpt";
    "kill-pane" ["killp"]: "a", "t";
    "list-panes" ["lsp"]: "asr", "FfOt";
    "copy-mode" []: "euq", "t";
    "toggle-fixed-size" []: "", "t";
    "toggle-floating" []: "", "t";
    "minimize-window" []: "", "t";
    "restore-window" []: "", "t";
    "select-pane" ["selectp"]: "DdeLlMmRUZ", "PtT";
    "last-pane" ["lastp"]: "deZ", "t";
    "resize-pane" ["resizep"]: "DLMRTUZ", "txy";
    "swap-pane" ["swapp"]: "dDUZ", "st";
    "break-pane" ["breakp"]: "abdPW", "Fnst";
    "join-pane" ["joinp"]: "bdfhv", "lpst";
    "rotate-window" ["rotatew"]: "DUZ", "t";
    "capture-pane" ["capturep"]: "aCeJNpPq", "bESt";
    "send-keys" ["send"]: "FHKlMRX", "cNt";
    "send-prefix": "2", "t";
    "display-panes" ["displayp"]: "bN", "dt";
    "respawn-pane" ["respawnp"]: "k", "cet";

    "set-option" ["set"]: "aFgopqsuUw", "t";
    "show-options" ["show"]: "AgHpqsvw", "t";
    "display-message" ["display"]: "aIlNpv", "cdFt";
    "list-keys" ["lsk"]: "1aN", "PT";
    "set-buffer" ["setb"]: "aw", "bn";
    "list-buffers" ["lsb"]: "r", "FfO";
    "show-buffer" ["showb"]: "", "b";
    "paste-buffer" ["pasteb"]: "dpr", "bst";
    "delete-buffer" ["deleteb"]: "", "b";
    "show-environment" ["showenv"]: "ghs", "t";
    "set-environment" ["setenv"]: "Fghru", "t";
}

pub fn lookup(name: &str) -> Result<&'static CommandSpec, String> {
    if let Some(spec) = COMMANDS
        .iter()
        .find(|s| s.name == name)
        .or_else(|| COMMANDS.iter().find(|s| s.aliases.contains(&name)))
    {
        return Ok(spec);
    }
    let mut matches = COMMANDS.iter().filter(|s| s.name.starts_with(name));
    let Some(first) = matches.next() else {
        return Err(format!("unknown command: {name}"));
    };
    let mut names = vec![first.name];
    names.extend(matches.map(|s| s.name));
    if names.len() == 1 {
        return Ok(first);
    }
    names.sort_unstable();
    Err(format!(
        "ambiguous command: {name}, could be: {}",
        names.join(", ")
    ))
}
