#![deny(unsafe_code)]
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
pub const PROTOCOL: &str = "2026-07-28";
pub const MAX_SKILL: usize = 1024 * 1024;
pub const RESPONSE_LIMIT: usize = 6 * MAX_SKILL + 1024 * 1024;
pub fn discover(mut rpc: impl FnMut(&str, Value, usize) -> Result<Value>) -> Result<Vec<Value>> {
    let cap = rpc(
        "server/discover",
        json!({"protocolVersion":PROTOCOL,"_meta":{"io.modelcontextprotocol/skills":{}}}),
        RESPONSE_LIMIT,
    )?;
    if cap
        .pointer("/capabilities/extensions/io.modelcontextprotocol~1skills")
        .is_none()
    {
        return Ok(vec![]);
    }
    let mut seen = BTreeSet::new();
    let mut params = json!({});
    let mut all = Vec::new();
    let mut uris = BTreeSet::new();
    let mut total = 0;
    loop {
        let page = rpc("skills/list", params, RESPONSE_LIMIT)?;
        total += serde_json::to_vec(&page)?.len();
        ensure!(total <= RESPONSE_LIMIT, "response-too-large");
        for skill in page["skills"]
            .as_array()
            .ok_or_else(|| anyhow::anyhow!("bad skills"))?
        {
            let uri = skill["uri"]
                .as_str()
                .ok_or_else(|| anyhow::anyhow!("missing uri"))?;
            let name = skill["name"]
                .as_str()
                .ok_or_else(|| anyhow::anyhow!("missing name"))?;
            let root = uri.trim_end_matches('/');
            ensure!(root.rsplit('/').next() == Some(name) && !name.is_empty() && safe(root));
            let mut found = false;
            for resource in skill["resources"]
                .as_array()
                .ok_or_else(|| anyhow::anyhow!("missing resources"))?
            {
                let path = resource["uri"]
                    .as_str()
                    .and_then(|u| u.strip_prefix(&format!("{root}/")))
                    .ok_or_else(|| anyhow::anyhow!("outside skill root"))?;
                ensure!(safe(path) && !path.starts_with('/'));
                found |= path == "SKILL.md"
            }
            ensure!(found);
            if uris.insert(uri.to_string()) {
                all.push(skill.clone())
            }
        }
        let Some(cursor) = page["nextCursor"].as_str() else {
            break;
        };
        if cursor.is_empty() || !seen.insert(cursor.to_string()) {
            break;
        }
        ensure!(seen.len() <= 256);
        params = json!({"cursor":cursor});
    }
    Ok(all)
}
fn safe(s: &str) -> bool {
    !s.contains(['%', '\\', '#', '?', '\0']) && !s.split('/').any(|p| matches!(p, "." | ".."))
}
pub fn verify<'a>(bytes: &'a [u8], digest: Option<&str>) -> Result<&'a str> {
    ensure!(bytes.len() <= MAX_SKILL, "response-too-large");
    if let Some(expected) = digest {
        ensure!(
            format!("{:x}", Sha256::digest(bytes)).eq_ignore_ascii_case(expected),
            "verification failed"
        )
    }
    let text = std::str::from_utf8(bytes)?;
    if text.lines().next() == Some("---") {
        let mut pos = 0;
        let mut closed = false;
        for line in text.split_inclusive('\n').skip(1) {
            if line.trim_end() == "---" {
                closed = true;
                break;
            }
            pos += line.len();
            ensure!(pos <= 32768, "frontmatter too large")
        }
        ensure!(closed)
    }
    Ok(text)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cursor_and_digest() {
        let mut n = 0;
        let results=discover(|method,_,_|{n+=1;Ok(if method=="server/discover"{json!({"capabilities":{"extensions":{"io.modelcontextprotocol/skills":{}}}})}else{json!({"skills":[{"name":"a","uri":"skill://x/a","resources":[{"uri":"skill://x/a/SKILL.md"}]}],"nextCursor":"repeat"})})}).unwrap();
        assert_eq!((results.len(), n), (1, 3));
        assert!(verify(b"modified", Some("bad")).is_err());
        assert!(!safe("%2e%2e/path"));
    }
}
