#[cfg(test)]
use std::collections::HashMap;

use gpui_kit::*;

pub fn notify_after_draw(window: &Window, cx: &mut App) {
    let view_id = window.current_view();
    cx.defer(move |cx| cx.notify(view_id));
}

pub fn render_cached<V: Render>(view: Entity<V>, window: &Window) -> Div {
    // gpui rebuilds the accessibility tree every frame and leaves out the views it reuses.
    if window.is_a11y_active() {
        return div().child(view);
    }
    let view_id = view.entity_id();
    div()
        .child(view.cached(StyleRefinement::default().size_full()))
        .child(render_hover_probe(view_id))
}

// What covers a view or uncovers it changes its hover without moving the pointer, and a reused
// view keeps the hover it was drawn with.
fn render_hover_probe(view_id: EntityId) -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox, window, cx| {
            let is_hovered = hitbox.is_hovered(window);
            let id = ElementId::named_usize("hover", view_id.as_u64() as usize);
            let was_hovered = window.with_global_id(id, |id, window| {
                window.with_element_state(id, |was_hovered, _| (was_hovered, is_hovered))
            });
            if was_hovered.is_some_and(|was_hovered| was_hovered != is_hovered) {
                cx.defer(move |cx| cx.notify(view_id));
            }
        },
    )
    .absolute()
    .inset_0()
}

#[cfg(test)]
#[derive(Default)]
struct RenderCounts(HashMap<EntityId, usize>);

#[cfg(test)]
impl Global for RenderCounts {}

#[cfg(test)]
pub fn record_render<V: Render>(cx: &mut Context<V>) {
    let view_id = cx.entity_id();
    let counts = cx.default_global::<RenderCounts>();
    *counts.0.entry(view_id).or_default() += 1;
}

#[cfg(test)]
pub fn count_renders(view_id: EntityId, cx: &App) -> usize {
    let counts = cx.try_global::<RenderCounts>();
    counts
        .and_then(|counts| counts.0.get(&view_id).copied())
        .unwrap_or_default()
}
