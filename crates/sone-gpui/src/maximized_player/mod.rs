mod background;
mod bar;
mod controls;
mod cover;
mod cursor;
mod info;
mod lyrics;
mod state;
mod tiers;
mod view;

pub(crate) use controls::{ControlsVisibility, HIDE_DELAY};
pub(crate) use cursor::hide_cursor;
pub use state::MaximizedPlayer;
pub use view::MaximizedView;
pub(crate) use view::FADE_DURATION;

#[cfg(test)]
mod tests;
