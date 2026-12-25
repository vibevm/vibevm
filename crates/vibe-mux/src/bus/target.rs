//! Parse selectors without guessing which object a bare name refers to.
use crate::protocol::{PaneId, SessionId, WindowId};
use std::str::FromStr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selector {
    Session(SessionId),
    Window(WindowId),
    Pane(PaneId),
    Index(u64),
    Name(String),
    Exact(String),
    Top,
    Bottom,
    Left,
    Right,
    Last,
    Next,
    Previous,
    Marked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Bare(Selector),
    Qualified {
        session: Option<Selector>,
        window: Option<Selector>,
        pane: Option<Selector>,
    },
}

fn number(text: &str) -> Result<u64, &'static str> {
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err("invalid target number");
    }
    text.parse().map_err(|_| "invalid target number")
}

impl FromStr for Selector {
    type Err = &'static str;
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Ok(match text {
            "" | "=" => return Err("empty selector"),
            "{top}" => Self::Top,
            "{bottom}" => Self::Bottom,
            "{left}" => Self::Left,
            "{right}" => Self::Right,
            "{last}" => Self::Last,
            "{next}" => Self::Next,
            "{previous}" => Self::Previous,
            "{marked}" => Self::Marked,
            _ if text.starts_with('=') => Self::Exact(text[1..].into()),
            _ if text.starts_with('$') => Self::Session(SessionId(number(&text[1..])?)),
            _ if text.starts_with('@') => Self::Window(WindowId(number(&text[1..])?)),
            _ if text.starts_with('%') => Self::Pane(PaneId(number(&text[1..])?)),
            _ if text.starts_with('{') || text.ends_with('}') => return Err("unknown selector"),
            _ if text.bytes().all(|b| b.is_ascii_digit()) => Self::Index(number(text)?),
            _ => Self::Name(text.into()),
        })
    }
}

fn part(text: &str, level: char) -> Result<Option<Selector>, &'static str> {
    if text.is_empty() {
        return Ok(None);
    }
    if text.contains([':', '.']) || (text.starts_with(['$', '@', '%']) && !text.starts_with(level))
    {
        return Err("invalid qualified target");
    }
    Ok(Some(text.parse()?))
}

impl FromStr for Target {
    type Err = &'static str;
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if !text.contains([':', '.']) {
            return Ok(Self::Bare(text.parse()?));
        }
        let (session, rest) = text.split_once(':').unwrap_or(("", text));
        let (window, pane) = rest.split_once('.').unwrap_or((rest, ""));
        Ok(Self::Qualified {
            session: part(session, '$')?,
            window: part(window, '@')?,
            pane: part(pane, '%')?,
        })
    }
}
