//! Ritepad application root view, state and event controller.

pub mod actions;
pub mod file_assoc;
pub mod input;
pub mod overlays;
pub mod render;
pub mod search;
pub mod settings;
pub mod state;
pub mod tabs;

pub use input::InputDispatcher;
pub use search::*;
pub use settings::AppSettings;
pub use state::*;
pub use tabs::*;
