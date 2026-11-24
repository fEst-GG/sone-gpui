mod appearance;

use gpui_kit::*;

use appearance::DerivedTheme;

struct Shell;

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = DerivedTheme::global(cx);
        div()
            .size_full()
            .bg(theme.bg_overlay)
            .text_color(theme.text_primary)
    }
}

fn main() {
    gpui_kit::application().run(|cx| {
        gpui_kit::init(cx);
        appearance::apply_theme(appearance::DEFAULT_THEME, cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(1200.), px(800.)), cx)),
            titlebar: Some(TitlebarOptions {
                title: Some("SONE".into()),
                ..Default::default()
            }),
            app_id: Some("sone-gpui".into()),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, |_, cx| cx.new(|_| Shell))
            .expect("failed to open window");
    });
}
