//! User-approved exchanges with messengers and Hermes.
pub type Result<T> = std::result::Result<T, String>;
pub mod hermes;
mod messenger;
pub use messenger::*;
mod signal;
pub use signal::available as signal_available;

pub mod memory;
