mod artist;
mod button;
mod card_row;
mod collection;
mod feed;
mod focus;
mod home;
mod item_screen;
mod keyboard;
mod keys;
mod media;
mod menu;
mod mode;
mod now_playing;
mod page;
mod profile;
mod prompt;
mod quick_access;
mod save_for_later;
mod search;
mod shell;
mod track_list;
mod track_row;

use crate::navigation::AppView;

pub use mode::{requests_tv_mode, TvMode};
pub use shell::TvShell;

pub enum TvRequest {
    Open(AppView),
    ShowNowPlaying,
    ShowHome,
}
