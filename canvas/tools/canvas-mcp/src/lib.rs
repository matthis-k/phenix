//! MCP adapter for the control mode of Phenix Canvas.
//!
//! The application does the work: it takes input, reports state, renders and
//! plays scenarios. This crate starts it, passes commands through and turns a
//! session into a scenario file. CI plays those files without this server.

pub mod app;
pub mod server;
