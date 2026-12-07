//! Attach declaration data to its owning domain before applying signed selection.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-KIRO-AND-SCHEMAS");
use super::{Domain, DomainRow, join};
use crate::tracks::import_dialect::{PreviewContext, held_with_schemas_cached};

pub(super) fn attach(
    d: &Domain<'_>,
    row: &mut DomainRow,
    markers: &[(&str, Vec<String>)],
    bound: impl Fn(&str) -> bool,
    ctx: &PreviewContext,
) {
    // Missing enrollment evidence gates promotion, not observation of foreign inputs.
    if markers.len() > 1 {
        return;
    }
    let (source, recipe) = match markers {
        [("L4a", _)] => (join(d.root, "openspec"), Some(("openspec", "2.2"))),
        [("L4b", _)] => (d.root.into(), Some(("speckit", "1.4"))),
        [("L4c", _)] => (d.root.into(), Some(("kiro", "1.0"))),
        _ => (d.root.into(), None),
    };
    if !bound(&source) {
        preview(d, row, &source, recipe, ctx);
    }
}

pub(super) fn preview(
    d: &Domain<'_>,
    row: &mut DomainRow,
    source: &str,
    recipe: Option<(&str, &str)>,
    ctx: &PreviewContext,
) {
    let paths = d
        .files()
        .filter(|(p, _)| super::local(source, p).is_some())
        .map(|(p, _)| p);
    match held_with_schemas_cached(d.project, source, recipe, paths, ctx) {
        Ok(result) => row.import_preview = result,
        Err(code) => row.missing.push(format!("import preview: {code}")),
    }
}
