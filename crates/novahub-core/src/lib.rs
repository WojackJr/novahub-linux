//! Portable controller logic, ported from NovaLite.Core (NovaHub 1.0.1, MIT).
//!
//! This crate contains no platform code: no Windows, no Linux, no UI.

pub mod battery;
pub mod circularity;
pub mod decoders;
pub mod mapping;
pub mod modes;
pub mod model;
pub mod monitor;
pub mod transport;
