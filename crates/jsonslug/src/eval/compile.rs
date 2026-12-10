//! The loader has no module reader. Do not register ambient environment access.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use crate::{Error, Result};
use jaq_core::{
    Filter,
    data::JustLut,
    load::{Arena, File, Loader},
};
use jaq_json::Val;
pub(super) fn compile(text: &str) -> Result<Filter<JustLut<Val>>> {
    let defs = jaq_core::defs()
        .chain(jaq_std::defs())
        .chain(jaq_json::defs());
    let arena = Arena::default();
    let modules = Loader::new(defs)
        .load(
            &arena,
            File {
                code: text,
                path: (),
            },
        )
        .map_err(|_| Error::Invalid("invalid filter or disallowed module"))?;
    let funs = jaq_core::funs()
        .chain(jaq_std::funs())
        .chain(jaq_json::funs())
        .filter(|(name, _, _)| *name != "env");
    jaq_core::Compiler::default()
        .with_funs(funs)
        .compile(modules)
        .map_err(|_| Error::Invalid("filter compilation failed"))
}
