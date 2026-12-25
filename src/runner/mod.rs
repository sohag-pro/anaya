//! The Runner: repository build environments on a remote host, run with Podman over SSH.

pub mod engine;
pub mod fake;
pub mod ssh;

pub use engine::{Engine, EngineError, EngineResult, ExecResult};
