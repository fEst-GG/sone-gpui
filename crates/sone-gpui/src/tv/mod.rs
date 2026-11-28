mod button;
mod focus;
mod home;
mod item_screen;
mod keys;
mod mode;
mod now_playing;
mod shell;

use crate::navigation::AppView;

pub use mode::{requests_tv_mode, TvMode};
pub use shell::TvShell;

pub enum TvRequest {
    Open(AppView),
    ShowNowPlaying,
    ShowHome,
}
