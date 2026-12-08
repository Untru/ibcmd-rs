//! Encoder for 1C configuration storage. The existing Rust decoder handles
//! reads, including data produced by other DEFLATE implementations.

#[allow(unsafe_code)]
mod encoder;

pub use encoder::encode;
