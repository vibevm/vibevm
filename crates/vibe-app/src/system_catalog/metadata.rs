//! Parse menu metadata as data, never as shell commands.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-catalog");
use super::{SystemLauncher, SystemOrigin};
use std::{collections::BTreeMap, fs, path::Path};

fn text(path: &Path) -> Option<String> {
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > 1024 * 1024 {
        return None;
    }
    fs::read_to_string(path).ok()
}

pub(super) fn desktop(path: &Path) -> Option<SystemLauncher> {
    let data = text(path)?;
    let fields: BTreeMap<_, _> = data
        .lines()
        .map(str::trim)
        .skip_while(|line| *line != "[Desktop Entry]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.split_once('='))
        .collect();
    let get = |key: &str| fields.get(key).copied().unwrap_or("").trim();
    if !matches!(get("Type"), "" | "Application")
        || ["Hidden", "NoDisplay"]
            .iter()
            .any(|key| get(key).eq_ignore_ascii_case("true"))
        || get("Name").is_empty()
    {
        return None;
    }
    let mut words = crate::exec_words(get("Exec")).ok()?.into_iter();
    let mut entry = SystemLauncher::new(
        SystemOrigin::DesktopEntry,
        path.file_stem()?.to_str()?,
        get("Name"),
        words.next()?.into(),
    );
    for word in words {
        match word.as_str() {
            // exec_words normalizes desktop field codes to launcher templates.
            "{file}" | "{files}" | "{url}" | "{urls}" | "%f" | "%F" | "%u" | "%U" => {}
            "%c" => entry.args.push(entry.name.clone()),
            "%k" => entry.args.push(path.display().to_string()),
            "%i" => {
                if !get("Icon").is_empty() {
                    entry.args.extend(["--icon".into(), get("Icon").into()])
                }
            }
            _ => entry.args.push(word.replace("%%", "%")),
        }
    }
    let list = |key: &str| {
        get(key)
            .split(';')
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect()
    };
    entry.terminal = get("Terminal").eq_ignore_ascii_case("true");
    entry.categories = list("Categories");
    entry.keywords = list("Keywords");
    entry.description = fields.get("Comment").map(|s| s.to_string());
    entry.working_directory = fields.get("Path").map(Into::into);
    Some(entry)
}

pub(super) fn bundle(path: &Path) -> Option<SystemLauncher> {
    let contents = path.join("Contents");
    let data = text(&contents.join("Info.plist"))?;
    let value = |key: &str| {
        let rest = data
            .split_once(&format!("<key>{key}</key>"))?
            .1
            .trim_start();
        let raw = rest.strip_prefix("<string>")?.split_once("</string>")?.0;
        Some(
            raw.replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&amp;", "&"),
        )
    };
    let stem = path.file_stem()?.to_str()?;
    let exe = value("CFBundleExecutable")?;
    if Path::new(&exe).file_name()?.to_str()? != exe {
        return None;
    }
    let name = value("CFBundleDisplayName")
        .or_else(|| value("CFBundleName"))
        .unwrap_or_else(|| stem.into());
    let id = value("CFBundleIdentifier").unwrap_or_else(|| stem.into());
    Some(SystemLauncher::new(
        SystemOrigin::MacApp,
        &id,
        &name,
        contents.join("MacOS").join(exe),
    ))
}
