//! env-example-sync (Rust v0.2.0): compare and sync `.env` with `.env.example`
//! without ever printing secret values, and check that env keys used in code
//! are documented.
//!
//! Pure Rust rewrite of the v0.1.0 Python CLI — same commands, reports, exit
//! codes and byte-identical output (with the version string bumped).

pub mod cli;
pub mod diffing;
pub mod errors;
pub mod helptext;
pub mod infer;
pub mod json;
pub mod parser;
pub mod printable_table;
pub mod pytext;
pub mod refs;
pub mod syncing;

pub const VERSION: &str = "0.2.0";
pub const TOOL_NAME: &str = "env-example-sync";
