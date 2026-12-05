#![forbid(unsafe_code)]

//! Native metadata-family compilers, bootstrap identities and source profiles.

pub mod compiler;
pub mod profile_registry;

pub use compiler::CompileAxes;
