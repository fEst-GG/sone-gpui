use std::time::Duration;

use gpui_kit::*;

use crate::appearance::DerivedTheme;

const BAR_MIN_SCALE: f32 = 0.4;
const BAR_PERIODS_MS: [u64; 3] = [1000, 1250, 1000];
const BAR_MAX_FPS: f32 = 30.;
const SPINNER_MAX_FPS: f32 = 60.;
pub const SKELETON_MAX_FPS: f32 = 30.;

pub fn spin(icon: Svg) -> Svg {
    icon.with_timed_transformation(
        TimedTransformation::rotation(Duration::from_secs(1), Transformation::default())
            .with_max_fps(SPINNER_MAX_FPS),
    )
}

pub fn render_bounce_bars(width: f32, height: f32, gap: f32, theme: &DerivedTheme) -> Div {
    let pill_svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}"><rect width="{width}" height="{height}" rx="{}"/></svg>"#,
        width / 2.,
    );
    let min_pose = Transformation::scale(size(1., BAR_MIN_SCALE));
    let max_pose = Transformation::default();
    div()
        .flex()
        .items_end()
        .gap(px(gap))
        .h(px(height))
        .children(BAR_PERIODS_MS.into_iter().enumerate().map(|(bar, period)| {
            let (from, to) = match bar {
                2 => (min_pose, max_pose),
                _ => (max_pose, min_pose),
            };
            svg()
                .data(pill_svg.as_bytes())
                .w(px(width))
                .h(px(height))
                .text_color(theme.accent)
                .with_timed_transformation(
                    TimedTransformation::new(Duration::from_millis(period))
                        .from(from)
                        .to(to)
                        .alternate()
                        .with_easing(Easing::EaseInOut)
                        .with_max_fps(BAR_MAX_FPS),
                )
        }))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui_kit::{
        div, relative, Context, IntoElement, ParentElement, Render, Styled, TestAppContext, Window,
    };

    use super::{Duration, SKELETON_MAX_FPS};
    use crate::appearance::DerivedTheme;
    use crate::appearance::{apply_theme, DEFAULT_THEME};
    use crate::library::track_list::render_track_number;
    use crate::menu::render_spinner;

    const FRAME_INTERVAL: Duration = Duration::from_millis(6);
    const FRAME_COUNT: usize = 200;

    enum Content {
        TrackNumber,
        Spinner,
        Skeleton,
    }

    struct Probe {
        content: Content,
        render_count: Rc<Cell<usize>>,
    }

    impl Render for Probe {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.render_count.set(self.render_count.get() + 1);
            let theme = *DerivedTheme::global(cx);
            match self.content {
                Content::TrackNumber => render_track_number(0, true, true, None, &theme),
                Content::Spinner => render_spinner(16., &theme).into_any_element(),
                Content::Skeleton => (0..12)
                    .fold(div().flex().flex_col(), |column, index| {
                        column.child(crate::pages::page::render_skeleton_bar(
                            relative(0.5 + index as f32 * 0.01),
                            20.,
                            theme.hl_med,
                        ))
                    })
                    .into_any_element(),
            }
        }
    }

    fn count_re_renders(content: Content, cx: &mut TestAppContext) -> usize {
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_theme(DEFAULT_THEME, cx);
        });
        let render_count = Rc::new(Cell::new(0));
        let (_, cx) = cx.add_window_view({
            let render_count = render_count.clone();
            move |_, _| Probe {
                content,
                render_count,
            }
        });
        cx.run_until_parked();
        let initial_count = render_count.get();
        for _ in 0..FRAME_COUNT {
            cx.executor().advance_clock(FRAME_INTERVAL);
            cx.update(|window, cx| window.simulate_next_frame(cx));
            cx.run_until_parked();
        }
        render_count.get() - initial_count
    }

    #[gpui_kit::test]
    fn the_playing_bars_of_a_track_row_never_re_render_the_view(cx: &mut TestAppContext) {
        assert_eq!(count_re_renders(Content::TrackNumber, cx), 0);
    }

    #[gpui_kit::test]
    fn a_spinner_never_re_renders_the_view(cx: &mut TestAppContext) {
        assert_eq!(count_re_renders(Content::Spinner, cx), 0);
    }

    #[gpui_kit::test]
    fn twelve_skeleton_bars_re_render_the_view_at_most_thirty_times_a_second(
        cx: &mut TestAppContext,
    ) {
        let re_render_count = count_re_renders(Content::Skeleton, cx);
        let duration_secs = (FRAME_INTERVAL * FRAME_COUNT as u32).as_secs_f32();
        assert!(re_render_count as f32 <= duration_secs * SKELETON_MAX_FPS + 1.);
    }
}
