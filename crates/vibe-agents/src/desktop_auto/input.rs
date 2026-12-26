#![deny(unsafe_code)]
use super::{Action, Error, Os, shortcut};

#[derive(Debug, PartialEq, Eq)]
pub enum Caller<'a> {
    Person,
    Agent(&'a str),
}
pub fn attribute(agent_ancestor: Option<&str>, interactive: bool) -> Result<Caller<'_>, Error> {
    match agent_ancestor {
        Some("") => Err(Error::UnknownCaller),
        Some(a) => Ok(Caller::Agent(a)),
        None if interactive => Ok(Caller::Person),
        None => Err(Error::UnknownCaller),
    }
}
#[derive(Clone, Copy)]
pub enum Point {
    Element(u64),
    Coordinates(f64, f64),
}
impl Point {
    pub fn parse(index: Option<u64>, coords: Option<(f64, f64)>) -> Result<Self, Error> {
        match (index, coords) {
            (Some(i), None) => Ok(Self::Element(i)),
            (None, Some((x, y))) if x.is_finite() && y.is_finite() => Ok(Self::Coordinates(x, y)),
            _ => Err(Error::Invalid),
        }
    }
    fn valid(self) -> bool {
        match self {
            Self::Element(_) => true,
            Self::Coordinates(x, y) => x.is_finite() && y.is_finite(),
        }
    }
}
pub enum Input<'a> {
    Click(Point, &'a str, u32),
    Secondary(Point),
    Scroll(Point, &'a str, u32),
    Drag(Point, Point),
    Type(Option<u64>, &'a str),
    Press(&'a str),
    Hotkey(&'a str),
    Paste(&'a str),
    SetValue(u64, &'a str),
}
impl<'a> Input<'a> {
    pub fn validate(
        &self,
        os: Os,
        window_id: Option<u64>,
        window_index: Option<u64>,
        element_typing: bool,
        clipboard_limit: usize,
    ) -> Result<Action<'a>, Error> {
        if window_id.is_some() && window_index.is_some() {
            return Err(Error::Invalid);
        }
        match *self {
            Self::Click(_, "middle", _) => Err(Error::Blocked),
            Self::Click(p, "left" | "right", 1..)
            | Self::Secondary(p)
            | Self::Scroll(p, "left" | "right" | "up" | "down", 1..)
                if p.valid() =>
            {
                Ok(Action::Input)
            }
            Self::Drag(a, b)
                if a.valid()
                    && b.valid()
                    && std::mem::discriminant(&a) == std::mem::discriminant(&b) =>
            {
                Ok(Action::Input)
            }
            Self::Type(Some(_), _) if !element_typing => Err(Error::Unsupported),
            Self::Paste(s) if s.len() > clipboard_limit => Err(Error::Invalid),
            Self::Type(..) | Self::SetValue(..) | Self::Paste(_) => Ok(Action::Input),
            Self::Press(keys) | Self::Hotkey(keys) => {
                if keys.chars().count() > 256 {
                    return Err(Error::Invalid);
                }
                let effect = shortcut(os, keys)?;
                if effect.is_none()
                    && (keys.chars().any(|c| c.is_control() || c.is_whitespace())
                        || matches!(self, Self::Press(_)) != (keys == "+" || !keys.contains('+')))
                {
                    return Err(Error::Invalid);
                }
                Ok(Action::Keys(os, keys))
            }
            _ => Err(Error::Invalid),
        }
    }
}
pub fn verify_value(requested: &str, read_back: Option<&str>) -> Result<(), Error> {
    if read_back.is_some_and(|s| s != requested) {
        Err(Error::VerificationFailed)
    } else {
        Ok(())
    }
}
