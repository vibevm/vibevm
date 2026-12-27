#![deny(unsafe_code)]
//! Host-independent lifecycle and terminal observations.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A01-status-model#attention"
);
pub mod transfer;
pub mod types;
pub use types::*;

pub mod status;
pub use status::StatusEngine;
pub mod artifacts;
pub mod attention;
pub mod delivery;
pub mod hooks;
pub mod launch_seam;
pub mod osc7501;
pub mod readiness;
pub mod rules;

mod service;
pub use service::AgentsService;

pub mod accounts;
pub mod backends;
pub mod browser;
pub mod catalog;
pub mod daemon;
pub mod desktop_auto;
pub mod sessions;
pub mod sets;

pub mod state_api;
pub mod term;

pub mod runtime;

pub mod orchestration;
pub mod teams;
pub mod trust;

pub mod chat;
pub mod review;

pub mod automations;
pub mod bots;
pub mod remote;
