mod action_button;
mod choice_list;
mod confirm_prompt;
mod section;
mod select;
mod setting_row;
mod slider;
mod status_banner;
mod switch;
#[cfg(test)]
mod tests;
mod text_field;

use std::rc::Rc;

use gpui_kit::*;

pub use action_button::{ActionButton, ButtonKind};
pub use choice_list::{Choice, ChoiceList, ChoiceStyle};
pub use confirm_prompt::ConfirmPrompt;
pub use section::{render_description, render_section_header};
pub use select::{Select, SelectOption};
pub use setting_row::{SettingGroup, SettingRow};
pub use slider::SettingSlider;
pub use status_banner::{render_status_banner, BannerTone};
pub use switch::Switch;
pub use text_field::TextField;

pub const DISABLED_OPACITY: f32 = 0.5;

pub type Handler = Rc<dyn Fn(&mut Window, &mut App)>;
