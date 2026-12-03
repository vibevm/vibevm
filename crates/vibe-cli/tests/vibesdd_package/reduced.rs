specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-DEPENDENCIES");

use super::support::registry;
use tempfile::TempDir;
use vibe_doc::examples::sandbox::copy_tree;

pub(super) const PACKAGES: [(&str, &str); 6] = [
    ("vibesdd", "1.0.14"),
    ("git-practices", "1.0.13"),
    ("git-conventional-commits", "1.0.13"),
    ("git-atomic-commits", "1.0.13"),
    ("git-autonomy", "1.0.13"),
    ("git-attribution-policy", "1.0.13"),
];

pub(super) fn reduced_registry() -> TempDir {
    let source = registry();
    let reduced = tempfile::tempdir().unwrap();
    for (name, version) in PACKAGES {
        let rel = format!("org.vibevm.world/{name}/v{version}");
        copy_tree(&source.join(&rel), &reduced.path().join(&rel)).unwrap();
    }
    reduced
}
