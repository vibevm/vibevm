use super::*;
use serde_json::Value;

pub(super) fn parse(
    doc: &Value,
    prefix: Option<&str>,
    exclude: &[String],
    drafts: bool,
    prereleases: bool,
    patterns: &BTreeMap<String, String>,
) -> Result<Page, RenderError> {
    let rows = doc
        .as_array()
        .ok_or_else(|| RenderError::template("GitHub releases must be an array"))?;
    let mut page = Page::default();
    for row in rows {
        let Some(raw) = row["tag_name"].as_str() else {
            page.1.push("release without tag_name".into());
            continue;
        };
        if (!drafts && row["draft"] == true)
            || (!prereleases && row["prerelease"] == true)
            || exclude.iter().any(|p| raw.starts_with(p))
        {
            page.1.push(format!("excluded release {raw}"));
            continue;
        }
        let Some(version) = raw.strip_prefix(prefix.unwrap_or("")) else {
            page.1.push(format!("unmatched release tag {raw}"));
            continue;
        };
        let mut r = match VersionRecord::plain(version) {
            Ok(r) => r,
            Err(e) => {
                page.1.push(e.message);
                continue;
            }
        };
        r.raw = raw.into();
        if !patterns.is_empty() {
            let mut platforms = BTreeSet::new();
            for (platform, pattern) in patterns {
                let name = pattern
                    .replace("{version}", version)
                    .replace("{version_raw}", raw);
                let Some(asset) = row["assets"]
                    .as_array()
                    .and_then(|a| a.iter().find(|v| v["name"] == name))
                else {
                    continue;
                };
                platforms.insert(platform.clone());
                let key = platform.replace('-', "_");
                if let Some(url) = asset["browser_download_url"].as_str() {
                    r.meta
                        .insert(format!("asset_url_{key}"), Scalar::String(url.into()));
                }
                if let Some(hash) = asset["digest"]
                    .as_str()
                    .and_then(|s| s.strip_prefix("sha256:"))
                    .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                {
                    r.meta.insert(
                        format!("asset_sha256_{key}"),
                        Scalar::String(hash.to_ascii_lowercase()),
                    );
                }
            }
            r.available_platforms = Some(platforms);
        }
        page.0.push(r);
    }
    Ok(page)
}
