//! Rendering a lowering to the files of its lowered tree (PROP-081 #LOWERED-TREE).
//! Every writer and every comparison of a lowered tree uses this one function.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-TREE");

use sha2::{Digest, Sha256};
use specmark::spec;

use crate::manifest::{LoweredManifest, ManifestDocument};
use crate::recipe::{Lowered, RecipeId, SourceTree};

/// The file name of the manifest of a lowered tree.
pub const LOWERED_MANIFEST_FILE: &str = "LOWERED.toml";

/// One file of a lowered tree; `path` is relative to the mount directory.
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-TREE")]
pub struct RenderedFile {
    pub path: String,
    pub bytes: Vec<u8>,
}

/// The files of the lowered tree of one lowering, sorted by path in byte
/// order: `LOWERED.toml` and one `<document path>.xml` per document. Pure:
/// equal inputs give byte-identical files. A document whose `source` is not
/// a file of `input` (a recipe never produces one) gets the SHA-256 of zero
/// bytes as its `source_sha256`.
///
/// ```
/// use vibe_dialect::{Lowered, RecipeId, SourceTree, render_tree};
/// let id = RecipeId { dialect: "example", edition: "1.0", revision: 1 };
/// let files = render_tree(id, "docs", &SourceTree::default(), &Lowered::default());
/// assert_eq!(files.len(), 1);
/// assert_eq!(files[0].path, "LOWERED.toml");
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-TREE")]
pub fn render_tree(
    id: RecipeId,
    source_directory: &str,
    input: &SourceTree,
    lowered: &Lowered,
) -> Vec<RenderedFile> {
    let mut files = Vec::new();
    let mut documents = Vec::new();
    for document in &lowered.documents {
        let bytes = vibe_specdoc::to_xml(&document.doc).into_bytes();
        let source = input
            .files
            .iter()
            .find(|file| file.path == document.source)
            .map_or(&[][..], |file| file.bytes.as_slice());
        documents.push(ManifestDocument {
            path: document.path.clone(),
            space: document.space,
            change: document.change.clone(),
            source: document.source.clone(),
            source_sha256: sha256(source),
            output_sha256: sha256(&bytes),
            units: document.units.clone(),
        });
        files.push(RenderedFile {
            path: format!("{}.xml", document.path),
            bytes,
        });
    }
    documents.sort_by(|a, b| a.path.cmp(&b.path));
    let manifest = LoweredManifest {
        schema: 1,
        recipe: id.to_string(),
        converter_recipe: vibe_specdoc::CONVERTER_RECIPE.to_string(),
        source_directory: source_directory.to_string(),
        documents,
    };
    files.push(RenderedFile {
        path: LOWERED_MANIFEST_FILE.to_string(),
        bytes: manifest.to_toml().into_bytes(),
    });
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files
}

/// `sha256:` and 64 lowercase hexadecimal digits of `bytes`.
fn sha256(bytes: &[u8]) -> String {
    format!("sha256:{:x}", Sha256::digest(bytes))
}
