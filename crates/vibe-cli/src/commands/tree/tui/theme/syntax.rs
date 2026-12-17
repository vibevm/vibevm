//! Semantic syntax captures and their terminal styles.

#![deny(unsafe_code)]

use ratatui_core::style::{Color, Modifier, Style};

use super::{Palette, Rgb, Role, Theme, Tier, tier};

/// Language-independent captures, separate from the palette's UI roles.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum SyntaxToken {
    Keyword,
    Type,
    Function,
    Method,
    Variable,
    Constant,
    String,
    Number,
    Comment,
    Operator,
    Punctuation,
    Attribute,
    Tag,
    Heading,
    Link,
    Escape,
}

impl SyntaxToken {
    pub const ALL: &'static [Self] = &[
        Self::Keyword,
        Self::Type,
        Self::Function,
        Self::Method,
        Self::Variable,
        Self::Constant,
        Self::String,
        Self::Number,
        Self::Comment,
        Self::Operator,
        Self::Punctuation,
        Self::Attribute,
        Self::Tag,
        Self::Heading,
        Self::Link,
        Self::Escape,
    ];

    /// Shared fallback for palette defaults and the 16-colour projection.
    pub(super) fn role(self) -> Role {
        match self {
            Self::Keyword | Self::Heading => Role::Accent,
            Self::Type => Role::Gold,
            Self::Function | Self::Method | Self::Link | Self::String => Role::Foam,
            Self::Variable => Role::Text,
            Self::Number | Self::Constant => Role::VibeOrange,
            Self::Comment => Role::Muted,
            Self::Operator | Self::Punctuation => Role::Subtext,
            Self::Attribute | Self::Tag => Role::Love,
            Self::Escape => Role::Rose,
        }
    }
}

pub(super) fn default_syntax_rgb<P: Palette + ?Sized>(palette: &P, token: SyntaxToken) -> Rgb {
    match token {
        SyntaxToken::String => palette.rainbow()[2], // lime
        _ => palette.role(token.role()),
    }
}

pub(super) fn syntax_modifiers(token: SyntaxToken) -> Modifier {
    match token {
        SyntaxToken::Keyword | SyntaxToken::Heading => Modifier::BOLD,
        SyntaxToken::Comment => Modifier::ITALIC,
        SyntaxToken::Link => Modifier::UNDERLINED,
        _ => Modifier::empty(),
    }
}

fn t0_modifiers(token: SyntaxToken) -> Modifier {
    match token {
        SyntaxToken::String => Modifier::UNDERLINED,
        _ => syntax_modifiers(token),
    }
}

pub(super) fn project_syntax_style(theme: &Theme, token: SyntaxToken) -> Style {
    let fg = match theme.tier() {
        Tier::T3 => {
            let Rgb(r, g, b) = theme.palette_syntax_rgb(token);
            Color::Rgb(r, g, b)
        }
        Tier::T2 => tier::quantize_256(theme.palette_syntax_rgb(token)),
        Tier::T1 => tier::syntax_ansi_16(token, theme.is_light()),
        Tier::T0 => {
            return Style::new()
                .fg(Color::Reset)
                .add_modifier(t0_modifiers(token));
        }
    };
    Style::new().fg(fg).add_modifier(syntax_modifiers(token))
}

#[cfg(test)]
#[path = "syntax_tests.rs"]
mod syntax_tests;
