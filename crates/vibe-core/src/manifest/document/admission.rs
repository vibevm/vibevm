specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#REPO-PROVIDER-PACKAGES");

use super::{Manifest, ManifestWire};
use serde::de::{
    DeserializeSeed, IntoDeserializer, MapAccess, Visitor, value::MapAccessDeserializer,
};
use serde::{Deserialize, Deserializer};
use std::fmt;

/// Keep the presence of even an empty forbidden table. Typed defaults alone
/// cannot distinguish `[features]` from a manifest with no features section.
pub(super) struct CheckedManifestWire(ManifestWire);
struct Keys<A> {
    inner: A,
    forbidden: Option<String>,
}
impl<'de, A: MapAccess<'de>> MapAccess<'de> for Keys<A> {
    type Error = A::Error;
    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, A::Error> {
        let Some(key) = self.inner.next_key::<String>()? else {
            return Ok(None);
        };
        if self.forbidden.is_none()
            && !matches!(key.as_str(), "package" | "repository" | "compatibility")
        {
            self.forbidden = Some(key.clone());
        }
        seed.deserialize(key.into_deserializer()).map(Some)
    }
    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, A::Error> {
        self.inner.next_value_seed(seed)
    }
}
impl<'de> Deserialize<'de> for CheckedManifestWire {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Tables;
        impl<'de> Visitor<'de> for Tables {
            type Value = CheckedManifestWire;
            fn expecting(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt.write_str("a manifest table")
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                let mut keys = Keys {
                    inner: map,
                    forbidden: None,
                };
                let wire = ManifestWire::deserialize(MapAccessDeserializer::new(&mut keys))?;
                if wire.is_repo()
                    && let Some(key) = keys.forbidden
                {
                    return Err(serde::de::Error::custom(format!(
                        "repo package forbids top-level `{key}`"
                    )));
                }
                Ok(CheckedManifestWire(wire))
            }
        }
        deserializer.deserialize_map(Tables)
    }
}
impl TryFrom<CheckedManifestWire> for Manifest {
    type Error = String;
    fn try_from(input: CheckedManifestWire) -> Result<Self, String> {
        let manifest = Self::try_from(input.0)?;
        manifest
            .validate_repo_and_provider()
            .map_err(|e| e.to_string())?;
        Ok(manifest)
    }
}
