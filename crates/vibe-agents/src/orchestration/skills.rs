#![deny(unsafe_code)]
//! Load built-ins per launch from host-owned storage, never write provider directories.
use crate::sessions::history::agents_at;
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

pub fn attach(path: &Path, state: &Path, args: &mut Vec<String>) -> io::Result<()> {
    let Some(a) = agents_at(path) else {
        return Ok(());
    };
    for (group, key, name, description, body) in [
        (
            "cli",
            "agent_skill_install",
            "vibe-cli",
            "Inspect local agent terminals",
            "Use `vibe agents terminal list` to identify a terminal before using `vibe agents terminal read --terminal <id>`.",
        ),
        (
            "orchestration",
            "skill_install",
            "vibe-orchestration",
            "Coordinate worktrees and workers",
            "Inspect `vibe agents orchestration --help` before dispatch. Assign each worker a separate worktree and collect its result before integration.",
        ),
    ] {
        if a.get(group).and_then(|v| v.get(key)?.as_bool()) != Some(true) {
            continue;
        }
        let plugin = state.join(name);
        let skills = plugin.join("skills");
        let dir = skills.join(name);
        for p in [state, plugin.as_path(), &skills, &dir] {
            if !p.is_absolute() || p.is_symlink() {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            if !p.exists() {
                fs::create_dir(p)?;
            }
        }
        let mut file = tempfile::NamedTempFile::new_in(&dir)?;
        writeln!(
            file,
            "---\nname: {name}\ndescription: {description}\n---\n{body}"
        )?;
        file.persist(dir.join("SKILL.md"))?;
        args.extend([
            "--plugin-dir".into(),
            plugin.to_str().ok_or(io::ErrorKind::InvalidInput)?.into(),
        ]);
    }
    Ok(())
}
