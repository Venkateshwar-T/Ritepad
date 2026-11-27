//! Ritepad application root view, state and event controller.

pub mod actions;
pub mod input;
pub mod overlays;
pub mod render;
pub mod search;
pub mod state;
pub mod tabs;

pub use input::InputDispatcher;
pub use search::*;
pub use state::*;
pub use tabs::*;
