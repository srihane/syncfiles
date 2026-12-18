pub mod app;
pub mod autostart;
pub mod config;
pub mod discovery;
pub mod identity;
pub mod index;
pub mod net;
pub mod remote_desktop;
pub mod snapshot;
pub mod sync;
mod update;
pub mod web;

pub use app::{App, Options};

pub const DEFAULT_UI_PORT: u16 = 8484;
pub const DEFAULT_SYNC_PORT: u16 = 22100;
