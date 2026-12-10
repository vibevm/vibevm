//! Parse object entries before serde_json's usual last-key-wins conversion.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use crate::{CollectionSpec, Result, WriteResult, model::limits::MAX_IMPORT_BYTES, platform};
use serde::{
    Deserialize, Deserializer,
    de::{self, MapAccess, SeqAccess, Visitor},
};
use serde_json::{Map, Number, Value};
use std::{fmt, path::Path};
struct Strict(Value);
impl<'de> Deserialize<'de> for Strict {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        d.deserialize_any(StrictVisitor).map(Strict)
    }
}
struct StrictVisitor;
impl<'de> Visitor<'de> for StrictVisitor {
    type Value = Value;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("JSON value with unique object keys")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> std::result::Result<Value, A::Error> {
        let mut m = Map::new();
        while let Some(k) = a.next_key::<String>()? {
            if m.contains_key(&k) {
                return Err(de::Error::custom("duplicate JSON key"));
            }
            m.insert(k, a.next_value::<Strict>()?.0);
        }
        Ok(Value::Object(m))
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> std::result::Result<Value, A::Error> {
        let mut l = Vec::new();
        while let Some(v) = a.next_element::<Strict>()? {
            l.push(v.0);
        }
        Ok(Value::Array(l))
    }
    fn visit_bool<E: de::Error>(self, b: bool) -> std::result::Result<Value, E> {
        Ok(b.into())
    }
    fn visit_i64<E: de::Error>(self, n: i64) -> std::result::Result<Value, E> {
        Ok(n.into())
    }
    fn visit_u64<E: de::Error>(self, n: u64) -> std::result::Result<Value, E> {
        Ok(n.into())
    }
    fn visit_f64<E: de::Error>(self, n: f64) -> std::result::Result<Value, E> {
        Number::from_f64(n)
            .map(Value::Number)
            .ok_or_else(|| E::custom("invalid JSON number"))
    }
    fn visit_str<E: de::Error>(self, s: &str) -> std::result::Result<Value, E> {
        Ok(s.into())
    }
    fn visit_unit<E: de::Error>(self) -> std::result::Result<Value, E> {
        Ok(Value::Null)
    }
}
pub(super) fn parse(b: &[u8]) -> Result<Value> {
    Ok(serde_json::from_slice::<Strict>(b)?.0)
}
impl super::Store {
    /// Install a strictly parsed document and all its collection specs exactly once per marker.
    pub fn initialize_once(
        &mut self,
        bytes: &[u8],
        specs: &[CollectionSpec],
        marker_key: &str,
    ) -> Result<super::InitOutcome> {
        let marker = super::marker(marker_key)?;
        let value = parse(bytes)?;
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if super::meta::get(&tx, &marker)?.is_some() {
            return Ok(super::InitOutcome::AlreadyInitialized {
                revision: super::meta::revision(&tx)?,
            });
        }
        let res = super::transaction::apply(&tx, &value, specs, Some(0))?;
        super::meta::set(&tx, &marker, "1")?;
        tx.commit()?;
        Ok(super::InitOutcome::Initialized {
            revision: res.revision,
        })
    }
    /// Import once. A completed marker takes precedence over even a missing source file.
    pub fn import_json(&mut self, source: &Path, specs: &[CollectionSpec]) -> Result<WriteResult> {
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if super::meta::get(&tx, "init_marker")?.is_some() {
            return Ok(WriteResult {
                revision: super::meta::revision(&tx)?,
                changed: false,
            });
        }
        let value = parse(&platform::bounded(source, MAX_IMPORT_BYTES)?)?;
        let result = super::transaction::apply(&tx, &value, specs, None)?;
        super::meta::set(&tx, "init_marker", "1")?;
        tx.commit()?;
        Ok(result)
    }
}
