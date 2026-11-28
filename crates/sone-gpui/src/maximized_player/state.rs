use gpui_kit::*;

use crate::idle_inhibition::IdleInhibition;
use crate::mini_player::MiniPlayer;
use crate::playback::Player;

pub struct MaximizedPlayer {
    player: Entity<Player>,
    is_open: bool,
    is_lyrics_shown: bool,
    is_video_playing: bool,
    _player_observation: Subscription,
}

struct GlobalMaximizedPlayer(Entity<MaximizedPlayer>);

impl Global for GlobalMaximizedPlayer {}

impl MaximizedPlayer {
    pub fn init(player: Entity<Player>, cx: &mut App) {
        super::cursor::init(cx);
        let state = cx.new(|cx| Self {
            _player_observation: cx.observe(&player, |this: &mut Self, player, cx| {
                if this.is_open && player.read(cx).current_track().is_none() {
                    this.set_open(false, cx);
                }
                this.update_idle_inhibition(cx);
            }),
            player,
            is_open: false,
            is_lyrics_shown: false,
            is_video_playing: false,
        });
        cx.set_global(GlobalMaximizedPlayer(state));
    }

    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<GlobalMaximizedPlayer>().0.clone()
    }

    pub fn is_open(&self) -> bool {
        self.is_open
    }

    pub fn is_lyrics_shown(&self) -> bool {
        self.is_lyrics_shown
    }

    pub fn set_open(&mut self, is_open: bool, cx: &mut Context<Self>) {
        let has_track = self.player.read(cx).current_track().is_some();
        let is_mini_open = MiniPlayer::try_global(cx).is_some_and(|mini| mini.read(cx).is_open());
        if self.is_open == is_open || (is_open && (!has_track || is_mini_open)) {
            return;
        }
        self.is_open = is_open;
        self.update_idle_inhibition(cx);
        cx.notify();
    }

    pub fn set_video_playing(&mut self, is_video_playing: bool, cx: &mut Context<Self>) {
        self.is_video_playing = is_video_playing;
        self.update_idle_inhibition(cx);
    }

    fn update_idle_inhibition(&self, cx: &mut Context<Self>) {
        let is_playing = self.player.read(cx).is_playing();
        let is_screen_needed = (is_playing && self.is_open) || self.is_video_playing;
        IdleInhibition::set(is_playing || self.is_video_playing, is_screen_needed, cx);
    }

    pub fn toggle_lyrics(&mut self, cx: &mut Context<Self>) {
        self.is_lyrics_shown = !self.is_lyrics_shown;
        cx.notify();
    }
}
