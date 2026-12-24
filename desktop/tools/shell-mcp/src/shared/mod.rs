//! What a person shares of their own desktop, and nothing else.
//!
//! The desktop portal asks the person what to share, and hands out pictures of
//! only that. Hyprland's portal has no part for input. So `bounds` checks every
//! click and key before it is made.

mod bounds;
mod hyprland;
mod portal;
pub mod server;
mod video;
