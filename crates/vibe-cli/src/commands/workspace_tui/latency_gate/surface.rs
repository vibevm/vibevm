#![deny(unsafe_code)]

use super::super::Screen;
use crate::commands::tree::tui::ui::PreviewMode;
use LatencySurface::{MarkdownMode, Overlay, Screen as Tab};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OverlaySurface {
    Viewer,
    DiffViewer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LatencySurface {
    Screen(Screen),
    MarkdownMode(PreviewMode),
    Overlay(OverlaySurface),
}

pub(super) struct SurfaceSpec {
    pub name: &'static str,
    pub max_nav_bytes: usize,
    pub max_p95_ms: f64,
    pub strict_in_w1: bool,
}

pub(super) const ALL_SURFACES: &[LatencySurface] = &[
    Tab(Screen::Agents),
    Tab(Screen::Tree),
    Tab(Screen::Worktrees),
    Tab(Screen::Files),
    Tab(Screen::Repos),
    Tab(Screen::Network),
    Tab(Screen::Contribute),
    Tab(Screen::Settings),
    Tab(Screen::Projects),
    Tab(Screen::Bookmarks),
    Tab(Screen::Commit),
    Tab(Screen::Log),
    Tab(Screen::Branches),
    MarkdownMode(PreviewMode::Live),
    MarkdownMode(PreviewMode::Split),
    MarkdownMode(PreviewMode::Source),
    MarkdownMode(PreviewMode::Reading),
    Overlay(OverlaySurface::Viewer),
    Overlay(OverlaySurface::DiffViewer),
];

pub(super) fn surface_spec(surface: LatencySurface) -> SurfaceSpec {
    let name = match surface {
        Tab(Screen::Agents) => "Agents",
        Tab(Screen::Tree) => "Tree",
        Tab(Screen::Worktrees) => "Worktrees",
        Tab(Screen::Files) => "Files",
        Tab(Screen::Repos) => "Repos",
        Tab(Screen::Network) => "Network",
        Tab(Screen::Contribute) => "Contribute",
        Tab(Screen::Settings) => "Settings",
        Tab(Screen::Projects) => "Projects",
        Tab(Screen::Bookmarks) => "Bookmarks",
        Tab(Screen::Commit) => "Commit",
        Tab(Screen::Log) => "Log",
        Tab(Screen::Branches) => "Branches",
        MarkdownMode(PreviewMode::Live) => "Live",
        MarkdownMode(PreviewMode::Split) => "Split",
        MarkdownMode(PreviewMode::Source) => "Source",
        MarkdownMode(PreviewMode::Reading) => "Reading",
        Overlay(OverlaySurface::Viewer) => "Viewer",
        Overlay(OverlaySurface::DiffViewer) => "DiffViewer",
    };
    SurfaceSpec {
        name,
        max_nav_bytes: match surface {
            Overlay(_) | MarkdownMode(PreviewMode::Reading) => 8192,
            _ => 600,
        },
        max_p95_ms: 8.0,
        strict_in_w1: true,
    }
}
