specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-057#PIPE-EXAMPLE-RUNNER");

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;
use sha2::{Digest, Sha256};

use super::walk_error;
use crate::error::{DocError, Result};

/// Repair only digest changes attributable to path rewriting in this copy.
pub(super) fn refresh_retargeted(to: &Path, rewritten: &BTreeSet<PathBuf>) -> Result<()> {
    if rewritten.is_empty() {
        return Ok(());
    }
    let canonical = rewritten
        .iter()
        .map(|p| {
            p.canonicalize()
                .map_err(|e| DocError::io("resolving", p, e))
        })
        .collect::<Result<BTreeSet<_>>>()?;
    for entry in walkdir::WalkDir::new(to).sort_by_file_name() {
        let entry = entry.map_err(|e| walk_error(to, e))?;
        let path = entry.path();
        if entry.file_type().is_file() && path.ends_with(".vibe/specmap-authority.json") {
            refresh_inputs(path, rewritten, &canonical)?;
        }
    }
    Ok(())
}

fn refresh_inputs(
    path: &Path,
    rewritten: &BTreeSet<PathBuf>,
    canonical: &BTreeSet<PathBuf>,
) -> Result<()> {
    let bytes = fs::read(path).map_err(|e| DocError::io("reading", path, e))?;
    let mut value: Value =
        serde_json::from_slice(&bytes).map_err(|e| DocError::io("parsing", path, e.into()))?;
    let Some(inputs) = value.get_mut("inputs").and_then(Value::as_array_mut) else {
        return Ok(());
    };
    let mut changed = false;
    for input in inputs {
        let (Some(root), Some(relative), Some(previous)) = (
            input["root"].as_str(),
            input["path"].as_str(),
            input["sha256"].as_str(),
        ) else {
            continue;
        };
        let file = Path::new(root).join(relative);
        if !rewritten.contains(&file) && !file.canonicalize().is_ok_and(|p| canonical.contains(&p))
        {
            continue;
        }
        let bytes = fs::read(&file).map_err(|e| DocError::io("reading", &file, e))?;
        let digest = format!("{:x}", Sha256::digest(bytes));
        if previous != digest {
            input["sha256"] = Value::String(digest);
            changed = true;
        }
    }
    if changed {
        value.sort_all_objects();
        let bytes = serde_json::to_vec_pretty(&value)
            .map_err(|e| DocError::io("serializing", path, e.into()))?;
        fs::write(path, bytes).map_err(|e| DocError::io("writing", path, e))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::examples::sandbox::{Materialised, clone_for_example, display_path};

    #[test]
    fn clone_refreshes_only_rewritten_inputs_with_recorded_digests()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().join("parent");
        let work = root.join("work");
        let authority = ".vibe/specmap-authority.json";
        fs::create_dir_all(work.join(".vibe"))?;
        let lock = |root: &Path| {
            format!(
                "url = \"file://{}/registry/pkg\"\n",
                display_path(root).replace('\\', "/")
            )
        };
        fs::write(work.join("vibe.lock"), lock(&root))?;
        fs::write(work.join("specmap.toml"), "# not rewritten\n")?;
        let old_digest = format!("{:x}", Sha256::digest(lock(&root)));
        let stale = "0".repeat(64);
        let record = serde_json::json!({"inputs": [
            {"root": work, "path": "../work/vibe.lock", "sha256": old_digest},
            {"root": work, "path": "specmap.toml", "sha256": stale},
            {"root": work, "path": "vibe.lock", "sha256": null}
        ]});
        fs::write(work.join(authority), serde_json::to_vec(&record)?)?;
        let parent = Materialised {
            root,
            cwd: work,
            in_source_tree: false,
            protected: Default::default(),
        };
        let cloned = clone_for_example(&parent, tmp.path().join("child"))?;
        let bytes = fs::read(cloned.cwd.join("vibe.lock"))?;
        assert_eq!(bytes, lock(&cloned.root).as_bytes());
        let digest = format!("{:x}", Sha256::digest(bytes));
        assert_ne!(digest, old_digest);
        let cloned_record: Value = serde_json::from_slice(&fs::read(cloned.cwd.join(authority))?)?;
        let inputs = &cloned_record["inputs"];
        assert_eq!(inputs[0]["sha256"], digest);
        assert_eq!(inputs[1]["sha256"], stale);
        assert_eq!(inputs[2]["sha256"], Value::Null);
        Ok(())
    }
}
