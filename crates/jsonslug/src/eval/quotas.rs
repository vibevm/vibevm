//! Fixed protocol ceilings; callers can tighten the wall clock.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use crate::{Error, Result};
use std::time::Duration;
pub(crate) const FILTER: usize = 64 * 1024;
pub(crate) const INPUT: usize = 16 << 20;
pub(crate) const OUTPUT: usize = 8 << 20;
pub(crate) const COUNT: usize = 4096;
pub(super) const MEMORY: usize = 512 << 20;
/// Runtime deadline for a single isolated request.
/// ```
/// assert_eq!(jsonslug::EvalLimits::default().deadline.as_secs(),2);
/// ```
#[derive(Clone, Copy, Debug)]
pub struct EvalLimits {
    pub deadline: Duration,
}
impl Default for EvalLimits {
    fn default() -> Self {
        Self {
            deadline: Duration::from_secs(2),
        }
    }
}
pub(crate) fn check_filter(s: &str) -> Result<()> {
    if s.len() > FILTER {
        return Err(Error::Limit("filter bytes"));
    }
    // A string interpolation re-enters jq expression syntax until its matching ')'.
    let mut resume_string = Vec::new();
    let (mut depth, mut quoted, mut escape, mut comment) = (0usize, false, false, false);
    for b in s.bytes() {
        if comment {
            comment = b != b'\n';
            continue;
        }
        if quoted {
            if escape {
                if b == b'(' {
                    depth += 1;
                    if depth > 128 {
                        return Err(Error::Limit("filter depth"));
                    }
                    resume_string.push(depth);
                    quoted = false;
                }
                escape = false
            } else if b == b'\\' {
                escape = true
            } else if b == b'"' {
                quoted = false
            }
            continue;
        }
        match b {
            b'#' => comment = true,
            b'"' => quoted = true,
            b'(' | b'[' | b'{' => {
                depth += 1;
                if depth > 128 {
                    return Err(Error::Limit("filter depth"));
                }
            }
            b')' | b']' | b'}' => {
                if b == b')' && resume_string.last() == Some(&depth) {
                    resume_string.pop();
                    quoted = true;
                }
                depth = depth.saturating_sub(1);
            }
            _ => (),
        }
    }
    Ok(())
}
