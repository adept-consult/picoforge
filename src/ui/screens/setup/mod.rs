//! Setup screen — a guided first-time setup for people who just want a
//! working key: replace the factory PINs and optionally add their name.
//! Destructive and irreversible tools are not here.

pub mod pin_rules;
pub mod text;
pub mod view;
pub mod view_model;
pub use view_model::{SetupEvent, SetupViewModel};
