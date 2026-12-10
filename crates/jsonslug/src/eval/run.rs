//! Direct execution is private to the isolated worker and oracle tests.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use super::{compile, quotas};
use crate::{Error, Result};
use jaq_core::{Ctx, Vars, unwrap_valr};
use jaq_json::{Num, Val};
fn json(v: &Val, depth: usize) -> Result<()> {
    if depth > 128 {
        return Err(Error::Limit("output depth"));
    }
    match v {
        Val::Num(Num::Float(f)) if !f.is_finite() => {
            return Err(Error::Invalid("non-finite output"));
        }
        Val::BStr(_) => return Err(Error::Invalid("non-JSON byte string")),
        Val::TStr(s) if std::str::from_utf8(s).is_err() => {
            return Err(Error::Invalid("non-UTF8 output"));
        }
        Val::Obj(o) => {
            for (k, val) in o.iter() {
                if !matches!(k, Val::TStr(_)) {
                    return Err(Error::Invalid("non-string key"));
                }
                json(k, depth + 1)?;
                json(val, depth + 1)?
            }
        }
        Val::Arr(a) => {
            for val in a.iter() {
                json(val, depth + 1)?
            }
        }
        _ => (),
    }
    Ok(())
}
pub(super) fn evaluate(filter: &str, input: &[u8]) -> Result<Vec<u8>> {
    quotas::check_filter(filter)?;
    if input.len() > quotas::INPUT {
        return Err(Error::Limit("input"));
    }
    crate::store::strict_json(input)?;
    let input =
        jaq_json::read::parse_single(input).map_err(|_| Error::Invalid("invalid worker input"))?;
    let filter = compile::compile(filter)?;
    let ctx = Ctx::<jaq_core::data::JustLut<Val>>::new(&filter.lut, Vars::new([]));
    let mut bytes = vec![b'['];
    for (i, val) in filter.id.run((ctx, input)).map(unwrap_valr).enumerate() {
        if i == quotas::COUNT {
            return Err(Error::Limit("output count"));
        }
        let val = val.map_err(|_| Error::Invalid("filter evaluation failed"))?;
        json(&val, 0)?;
        if i != 0 {
            bytes.push(b',')
        }
        use std::fmt::Write;
        struct Bounded<'a>(&'a mut Vec<u8>);
        impl std::fmt::Write for Bounded<'_> {
            fn write_str(&mut self, text: &str) -> std::fmt::Result {
                if text.len() >= quotas::OUTPUT.saturating_sub(self.0.len()) {
                    return Err(std::fmt::Error);
                }
                self.0.extend_from_slice(text.as_bytes());
                Ok(())
            }
        }
        write!(Bounded(&mut bytes), "{val}").map_err(|_| Error::Limit("output bytes"))?;
    }
    bytes.push(b']');
    Ok(bytes)
}
