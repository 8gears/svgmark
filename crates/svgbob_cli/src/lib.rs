//! The `svgmark` binary's code: output formats for the CLI, and the HTTP service that
//! `svgmark --service` starts. A library so the service's integration tests can build the
//! router without a network socket.

pub mod markdown;
pub mod output;
pub mod service;
