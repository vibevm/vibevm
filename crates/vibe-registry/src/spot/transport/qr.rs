//! Ephemeral login handles. Never use diagnostic formatting to obtain a login URI.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-ACCOUNT");
use super::{AccountInfo, SessionToken};
use std::fmt;
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct QrLoginChallengeId(pub String);
#[derive(Clone)]
pub struct QrLoginToken {
    pub token_b64url: String,
    pub expires_unix: i64,
}
impl QrLoginToken {
    pub fn login_uri(&self) -> String {
        format!("tg://login?token={}", self.token_b64url)
    }
}
macro_rules! redact {
    ($ty:ident) => {
        impl fmt::Display for $ty {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("[REDACTED]")
            }
        }
        impl fmt::Debug for $ty {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(concat!(stringify!($ty), "([REDACTED])"))
            }
        }
    };
}
redact!(QrLoginToken);
redact!(QrLoginChallengeId);
#[derive(Debug)]
pub enum QrLoginState {
    Waiting(QrLoginToken),
    Password2faRequired,
    Authorized {
        session: SessionToken,
        info: AccountInfo,
    },
}
