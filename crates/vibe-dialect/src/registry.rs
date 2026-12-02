//! The fixed recipe list (PROP-081 #RECIPE-REGISTRY): no dynamic loading, no
//! plugin and no recipe supplied by a package.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#RECIPE-REGISTRY");

use specmark::spec;

use crate::patch::PatchBackend;
use crate::recipe::{AreaPath, LoweringRecipe, RecipeId};

static SPECKIT_1_4: crate::speckit::SpecKit14 = crate::speckit::SpecKit14;
static OPENSPEC_2_2: crate::openspec::OpenSpec22 = crate::openspec::OpenSpec22;

/// One recipe and its area per pair of dialect and edition, the latest revision of each.
fn editions() -> Vec<(&'static dyn LoweringRecipe, &'static [AreaPath])> {
    vec![
        (&OPENSPEC_2_2, crate::openspec::AREA),
        (&SPECKIT_1_4, crate::speckit::AREA),
    ]
}

fn find(
    dialect: &str,
    edition: &str,
) -> Option<(&'static dyn LoweringRecipe, &'static [AreaPath])> {
    editions().into_iter().find(|(recipe, _)| {
        let id = recipe.id();
        id.dialect == dialect && id.edition == edition
    })
}

/// The recipe whose id has exactly this dialect and edition.
///
/// ```
/// assert!(vibe_dialect::recipe("openspec", "9.9").is_none());
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#RECIPE-REGISTRY")]
pub fn recipe(dialect: &str, edition: &str) -> Option<&'static dyn LoweringRecipe> {
    find(dialect, edition).map(|(recipe, _)| recipe)
}

/// The ids of all recipes, sorted by dialect and then edition in byte order.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#RECIPE-REGISTRY")]
pub fn recipes() -> Vec<RecipeId> {
    let mut ids: Vec<RecipeId> = editions().iter().map(|(recipe, _)| recipe.id()).collect();
    ids.sort_by(|a, b| (a.dialect, a.edition).cmp(&(b.dialect, b.edition)));
    ids
}

/// The area of an edition, or `None` for a pair without a recipe.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#EDITION-AREA")]
pub fn area(dialect: &str, edition: &str) -> Option<&'static [AreaPath]> {
    find(dialect, edition).map(|(_, area)| area)
}

/// The patch backend of every edition that has one.
fn backends() -> Vec<(RecipeId, &'static dyn PatchBackend)> {
    vec![(
        crate::openspec::RECIPE_ID,
        &OPENSPEC_2_2 as &'static dyn PatchBackend,
    )]
}

/// The patch backend of an edition (PROP-081 #PATCH-BACKEND), or `None` for
/// a pair without one.
///
/// ```
/// assert!(vibe_dialect::patch_backend("speckit", "1.4").is_none());
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#RECIPE-REGISTRY")]
pub fn patch_backend(dialect: &str, edition: &str) -> Option<&'static dyn PatchBackend> {
    backends()
        .into_iter()
        .find(|(id, _)| id.dialect == dialect && id.edition == edition)
        .map(|(_, backend)| backend)
}
