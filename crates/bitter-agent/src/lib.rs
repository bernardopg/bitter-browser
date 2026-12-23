//! Automation of Bitter Browser for programs and AI agents.
//!
//! The browser listens on a Unix socket when it is started with
//! `--automation`. This crate holds everything that side and its clients
//! share, and everything a client needs without the browser's own code:
//!
//! - [`protocol`]: the messages on the socket.
//! - [`paths`]: where the socket and the session token are.
//! - [`client`]: a blocking client.
//! - [`launch`]: starting a browser when none runs.
//! - [`scope`]: the tabs of one client context in a shared browser.
//! - [`tools`]: the list of tools, for the command line and for MCP.
//! - [`cli`]: the `bitter-cli agent` command line.
//! - [`docs`]: shell completions, the manual page and the tool reference.
//! - [`har`]: the network list as a HAR document.
//! - [`mcp`]: a Model Context Protocol server on standard input and output.
//! - [`mcp_http`]: the same server over HTTP on loopback.

pub mod base64;
pub mod cli;
pub mod client;
pub mod docs;
pub mod har;
pub mod launch;
pub mod mcp;
pub mod mcp_http;
pub mod paths;
pub mod protocol;
pub mod scope;
#[cfg(test)]
mod test_support;
pub mod tools;
