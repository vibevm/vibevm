//! Declared top-level maps are decomposed into individually revisioned items.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
/// Paths are field names, dotted fields or JSON pointers into each item.
/// ```
/// use jsonslug::CollectionSpec;
/// let spec = CollectionSpec { name: "tasks".into(), index_paths: vec!["done".into()], fts_paths: vec![] };
/// assert_eq!(spec.index_paths.len(), 1);
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CollectionSpec {
    pub name: String,
    pub index_paths: Vec<String>,
    pub fts_paths: Vec<String>,
}
