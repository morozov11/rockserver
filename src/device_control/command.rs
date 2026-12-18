//! Typed command and presentation payloads with their wire serialization rules.
//!
//! The module keeps the public payload vocabulary stable while isolating validation and
//! stream-URI rules from the wire codec.

#[path = "command/codec.rs"]
mod codec;
#[path = "command/stream_uri.rs"]
mod stream_uri;
#[path = "command/types.rs"]
mod types;

pub use stream_uri::{StreamUriRejection, validate_stream_uri};
pub use types::*;
