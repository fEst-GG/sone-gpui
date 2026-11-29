mod cover_column;
mod credits;
pub(crate) mod lyrics;
mod player_tab;
mod queue;
mod requests;
mod row;
mod row_parts;
mod scroll_area;
mod source_link;
mod state;
mod suggested;
mod tab_bar;
#[cfg(test)]
mod tab_layout_tests;
#[cfg(test)]
mod tab_tests;
#[cfg(test)]
pub(crate) mod test_support;
#[cfg(test)]
mod tests;
mod transition;
mod view;

pub(crate) use cover_column::parse_vibrant_color;
pub(crate) use lyrics::{LineAnimation, Look};
pub(crate) use source_link::resolve_source_view;
pub use state::{Drawer, DrawerTab};
pub(crate) use transition::Transition;
pub use view::{DrawerView, PLAYER_BAR_HEIGHT};
