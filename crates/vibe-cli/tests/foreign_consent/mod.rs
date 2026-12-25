//! Migration helper: success fixtures explicitly review a dry-run before applying.
#![deny(unsafe_code)]
use assert_cmd::Command;
pub fn approve(command: &mut Command) -> &mut Command {
    let source = command.get_args().map(|a| a.to_owned()).collect::<Vec<_>>();
    let args: Vec<_> = source.iter().map(|a| a.to_string_lossy()).collect();
    if args.iter().any(|a| a == "--dry-run" || a == "--apply")
        || !args.windows(2).any(|p| {
            matches!(p[0].as_ref(), "mcp" | "skill")
                && matches!(p[1].as_ref(), "install" | "upgrade" | "uninstall")
        })
    {
        return command;
    }
    let mut preview = std::process::Command::new(command.get_program());
    preview.args(source.iter().filter(|a| *a != "--quiet" && *a != "-q"));
    preview.arg("--dry-run");
    if !args.iter().any(|a| a == "--json") {
        preview.arg("--json");
    }
    for (name, value) in command.get_envs() {
        if let Some(value) = value {
            preview.env(name, value);
        } else {
            preview.env_remove(name);
        }
    }
    if let Some(dir) = command.get_current_dir() {
        preview.current_dir(dir);
    }
    let output = preview.stdin(std::process::Stdio::null()).output().unwrap();
    // Invalid-input/refusal fixtures still exercise their original invocation.
    if !output.status.success() {
        return command;
    }
    let plan: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    command.args([
        "--apply",
        plan["plan_hash"].as_str().expect("preview plan_hash"),
    ])
}

pub trait ConsentCommand {
    fn approve(&mut self) -> &mut Self;
}
impl ConsentCommand for Command {
    fn approve(&mut self) -> &mut Self {
        approve(self)
    }
}
