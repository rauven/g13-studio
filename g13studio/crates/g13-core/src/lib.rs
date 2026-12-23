//! Platform-independent core of G13 Studio.
//!
//! - [`keys`]: G13 inputs and report decoding
//! - [`keycodes`]: keyboard keys a mapping can send
//! - [`gamepad`]: the virtual gamepad a mapping can press
//! - [`model`]: profiles, mappings, actions, triggers
//! - [`engine`]: timing engine that turns presses into output
//! - [`script`]: per-profile Rhai scripts
//! - [`runtime`]: the thread tying device input, profile, engine and scripts together
//! - [`memory`] / [`lgs`]: the G13's onboard memory and Logitech profile import
//! - [`store`]: saving profiles and settings to disk

pub mod engine;
pub mod gamepad;
pub mod keycodes;
pub mod keys;
pub mod lgs;
pub mod memory;
pub mod model;
pub mod runtime;
pub mod script;
pub mod store;

pub use keys::G13Key;
