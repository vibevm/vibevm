//! Private atomic publication. State is not Debug and parse errors cannot quote credentials.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use super::{
    auth,
    protocol::{SCHEMA, VERSION},
};
use crate::{Error, Result, platform};
use serde::{Deserialize, Serialize};
use std::{
    io::{ErrorKind, Read},
    path::Path,
};
#[derive(Serialize, Deserialize)]
pub(super) struct State {
    pub port: u16,
    pub token: String,
    pub instance_id: String,
    pub protocol_version: u32,
    pub schema_version: u32,
}
impl State {
    pub fn fresh(port: u16) -> Result<Self> {
        Ok(Self {
            port,
            token: auth::random()?,
            instance_id: auth::random()?,
            protocol_version: VERSION,
            schema_version: SCHEMA,
        })
    }
    pub fn publish(&self, dir: &Path) -> Result<()> {
        crate::replace_private(&dir.join("daemon.json"), &serde_json::to_vec(self)?)
    }
    pub fn load(dir: &Path) -> Result<Option<Self>> {
        let f = match platform::private_file(&dir.join("daemon.json"), false) {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let mut b = vec![];
        f.take(4097).read_to_end(&mut b)?;
        if b.len() > 4096 {
            return Err(Error::Authentication);
        }
        let s: Self = serde_json::from_slice(&b).map_err(|_| Error::Authentication)?;
        if s.protocol_version != VERSION || s.schema_version != SCHEMA {
            return Err(Error::Protocol);
        }
        if s.port == 0 || !auth::valid(&s.token) || !auth::valid(&s.instance_id) {
            return Err(Error::Authentication);
        }
        Ok(Some(s))
    }
}
