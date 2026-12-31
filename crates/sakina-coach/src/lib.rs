//! User-approved exchanges with messengers and local skills.
pub type Result<T> = std::result::Result<T, String>;
mod messenger;
pub mod skills;
pub use messenger::*;
mod signal;
pub use signal::available as signal_available;

pub mod memory;
