use gpui_kit::*;

use super::class_scene::render_tiny_entry;
use super::Layout;
use crate::mini_player::MiniView;
use crate::window_layout::ClassScene;

impl Layout {
    pub(super) fn render_tiny(
        &mut self,
        scene: Option<&ClassScene>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let player = self.player.clone();
        let view = self
            .tiny_view
            .get_or_insert_with(|| cx.new(|cx| MiniView::embedded(player, window, cx)))
            .clone();
        render_tiny_entry(scene, view)
    }
}
