use super::*;
use serde_json::Value;
const PLATFORMS: [&str; 6] = [
    "linux-x86_64",
    "linux-aarch64",
    "macos-x86_64",
    "macos-aarch64",
    "windows-x86_64",
    "windows-aarch64",
];

fn normalized(s: &str) -> String {
    s.split(['-', '.', '_'])
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase()
}
fn filename_version<'a>(file: &'a str, package: &str) -> Option<&'a str> {
    if let Some(stem) = file.strip_suffix(".whl") {
        let mut fields = stem.split('-');
        let name = fields.next()?;
        return (normalized(name) == package)
            .then(|| fields.next())
            .flatten();
    }
    let (name, raw) = file
        .strip_suffix(".tar.gz")
        .or_else(|| file.strip_suffix(".zip"))?
        .rsplit_once('-')?;
    (normalized(name) == package).then_some(raw)
}

// Prefer a matching binary to a universal wheel, then to a source archive.
fn rank(file: &str, platform: &str) -> Option<u8> {
    if file.ends_with(".tar.gz") || file.ends_with(".zip") {
        return Some(2);
    }
    let mut tags = file.strip_suffix(".whl")?.rsplit('-');
    let os = tags.next()?;
    let abi = tags.next()?;
    let py = tags.next()?;
    if os == "any" && abi == "none" && py.split('.').any(|s| s == "py3") {
        return Some(1);
    }
    os.split('.')
        .any(|tag| match platform {
            "linux-x86_64" | "linux-aarch64" => {
                (tag.starts_with("linux_")
                    || tag.starts_with("manylinux")
                    || tag.starts_with("musllinux"))
                    && tag.ends_with(if platform == "linux-aarch64" {
                        "_aarch64"
                    } else {
                        "_x86_64"
                    })
            }
            "macos-x86_64" | "macos-aarch64" => {
                tag.starts_with("macosx_")
                    && (tag.ends_with("_universal2")
                        || tag.ends_with(if platform == "macos-aarch64" {
                            "_arm64"
                        } else {
                            "_x86_64"
                        }))
            }
            "windows-x86_64" => tag == "win_amd64",
            "windows-aarch64" => tag == "win_arm64",
            _ => false,
        })
        .then_some(0)
}

pub(super) fn parse(
    doc: &Value,
    package: &str,
    exclude_yanked: bool,
    markers: &BTreeMap<String, String>,
) -> Result<Page, RenderError> {
    let mut grouped = BTreeMap::<&str, Vec<&Value>>::new();
    let mut page = Page::default();
    if let Some(releases) = doc["releases"].as_object() {
        for (raw, files) in releases {
            let files = files.as_array().ok_or_else(|| {
                RenderError::template(format!("release {raw} needs a file array"))
            })?;
            grouped.insert(raw, files.iter().collect());
        }
    } else if let Some(files) = doc["files"].as_array() {
        let package = normalized(package);
        for file in files {
            let name = file["filename"].as_str().unwrap_or("");
            if let Some(v) = filename_version(name, &package) {
                grouped.entry(v).or_default().push(file);
            } else {
                page.1.push(format!("unrecognized distribution {name}"));
            }
        }
    } else {
        return Err(RenderError::template(
            "PyPI document needs releases or files",
        ));
    }
    for (raw, files) in grouped {
        let Some(version) = pep440::canonical(raw) else {
            page.1.push(format!("unsupported Python version {raw}"));
            continue;
        };
        let mut r = VersionRecord::plain(&version)?;
        r.raw = raw.into();
        let files: Vec<_> = files
            .into_iter()
            .filter(|f| {
                !exclude_yanked || matches!(f.get("yanked"), None | Some(Value::Bool(false)))
            })
            .collect();
        if files.is_empty() {
            page.1.push(format!("{raw}: no non-yanked files"));
            continue;
        }
        let platforms: Vec<_> = if markers.is_empty() {
            PLATFORMS.to_vec()
        } else {
            markers.keys().map(String::as_str).collect()
        };
        let mut available = BTreeSet::new();
        for platform in platforms {
            let best = files
                .iter()
                .filter_map(|&f| {
                    let name = f["filename"].as_str()?;
                    let priority = if let Some(marker) = markers.get(platform) {
                        name.contains(marker).then_some(0)
                    } else {
                        rank(name, platform)
                    }?;
                    Some((priority, name, f))
                })
                .min_by_key(|&(priority, name, _)| (priority, name));
            if let Some((_, _, f)) = best {
                available.insert(platform.to_owned());
                let key = platform.replace('-', "_");
                for (field, value) in [
                    (
                        "sha256",
                        f.pointer("/hashes/sha256")
                            .or_else(|| f.pointer("/digests/sha256")),
                    ),
                    ("url", f.get("url")),
                ] {
                    if let Some(s) = value.and_then(Value::as_str) {
                        r.meta
                            .insert(format!("{field}_{key}"), Scalar::String(s.to_owned()));
                    }
                }
            }
        }
        r.available_platforms = Some(available);
        page.0.push(r);
    }
    Ok(page)
}
