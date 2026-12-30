//! Signal Finder — local signal radar and direction finder for Huawei modems.
//!
//! The crate is split into a library (so integration tests can drive the
//! router and modem client directly) and a thin `signal-finder` binary.

pub mod api;
pub mod config;
pub mod modem;
pub mod model;
pub mod netinfo;
pub mod poller;
pub mod state;
