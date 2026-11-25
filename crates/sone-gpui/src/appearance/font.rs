use std::sync::OnceLock;

use gpui_kit::base::Root;
use gpui_kit::component::text::Text;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{
    font, AnyView, AnyWindowHandle, App, AppContext, Context, Entity, Font, FontFallbacks, Render,
    Result, Styled, Window, WindowOptions,
};

use super::UI_FONT_FAMILY;

// gpui drops a fallback family whose face has no glyph for 'm', so the bundled
// SONE fonts are edited copies that map 'm' to space. Their names differ from the
// Noto families so a system install of those cannot be picked in their place.
const BUNDLED_FAMILIES: [&str; 3] = ["SONE Symbols", "SONE Emoji", "Noto Sans Symbols"];

fn locale_from_env(read_variable: impl Fn(&str) -> Option<String>) -> Option<String> {
    let language =
        read_variable("LANGUAGE").and_then(|value| value.split(':').next().map(str::to_owned));
    [
        language,
        read_variable("LC_ALL"),
        read_variable("LC_MESSAGES"),
        read_variable("LANG"),
    ]
    .into_iter()
    .flatten()
    .find(|value| !value.is_empty())
    .map(|value| {
        value
            .chars()
            .take_while(|&c| c != '.' && c != '@')
            .map(|c| if c == '_' { '-' } else { c })
            .collect()
    })
}

fn han_region(locale: Option<&str>) -> &'static str {
    match locale {
        Some("ja") => "JP",
        Some("ko") => "KR",
        Some("zh-HK") => "HK",
        Some("zh-TW") => "TC",
        _ => "SC",
    }
}

fn fallback_families(locale: Option<&str>) -> Vec<String> {
    BUNDLED_FAMILIES
        .iter()
        .map(|family| family.to_string())
        .chain([format!("Noto Sans CJK {}", han_region(locale))])
        .collect()
}

pub fn ui_font_fallbacks() -> FontFallbacks {
    static FALLBACKS: OnceLock<FontFallbacks> = OnceLock::new();
    FALLBACKS
        .get_or_init(|| {
            let locale = locale_from_env(|name| std::env::var(name).ok());
            FontFallbacks::from_fonts(fallback_families(locale.as_deref()))
        })
        .clone()
}

pub fn ui_font() -> Font {
    let mut ui_font = font(UI_FONT_FAMILY);
    ui_font.fallbacks = Some(ui_font_fallbacks());
    ui_font
}

pub fn new_root(view: impl Into<AnyView>, window: &mut Window, cx: &mut Context<Root>) -> Root {
    let mut root = Root::new(view, window, cx);
    root.style().text.font_fallbacks = Some(ui_font_fallbacks());
    root
}

pub fn open_window<V: Render>(
    options: WindowOptions,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V>,
) -> Result<(AnyWindowHandle, Entity<V>)> {
    let mut content = None;
    let window = cx.open_window(options, |window, cx| {
        let view = build(window, cx);
        content = Some(view.clone());
        cx.new(|cx| new_root(view, window, cx))
    })?;
    let view = content.expect("open_window ran its build closure");
    Ok((window.into(), view))
}

pub fn new_tooltip(text: impl Into<Text>) -> Tooltip {
    let mut tooltip = Tooltip::new(text);
    tooltip.style().text.font_fallbacks = Some(ui_font_fallbacks());
    tooltip
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui_kit::{
        canvas, div, px, size, AppContext, Context, FontFallbacks, IntoElement, ParentElement,
        Render, Styled, TestAppContext, Window,
    };

    use super::{
        fallback_families, han_region, locale_from_env, new_tooltip, open_window, ui_font,
        ui_font_fallbacks,
    };
    use crate::appearance::{apply_theme, DEFAULT_THEME, UI_FONT_FAMILY};

    #[test]
    fn bundled_families_come_first_and_the_han_font_last() {
        let families = fallback_families(Some("zh-TW"));
        assert_eq!(
            families,
            [
                "SONE Symbols",
                "SONE Emoji",
                "Noto Sans Symbols",
                "Noto Sans CJK TC"
            ]
        );
    }

    #[test]
    fn han_region_follows_the_cosmic_text_locale_match() {
        let regions: Vec<_> = [
            None,
            Some("ru-RU"),
            Some("ja-JP"),
            Some("ja"),
            Some("ko"),
            Some("zh-HK"),
            Some("zh-TW"),
        ]
        .map(han_region)
        .into();
        assert_eq!(regions, ["SC", "SC", "SC", "JP", "KR", "HK", "TC"]);
    }

    #[test]
    fn locale_comes_from_the_first_set_variable_in_bcp_47_form() {
        let env = |pairs: &'static [(&str, &str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| value.to_string())
            }
        };
        let parse_locale = |pairs| locale_from_env(env(pairs));
        assert_eq!(
            parse_locale(&[("LANG", "ru_RU.UTF-8")]),
            Some("ru-RU".into())
        );
        assert_eq!(
            parse_locale(&[("LC_ALL", "zh_TW@modifier"), ("LANG", "ja_JP")]),
            Some("zh-TW".into())
        );
        assert_eq!(
            parse_locale(&[("LANGUAGE", "ko:ja"), ("LANG", "de_DE")]),
            Some("ko".into())
        );
        assert_eq!(parse_locale(&[("LANG", "")]), None);
    }

    #[test]
    fn the_measuring_font_carries_the_fallbacks_of_the_painted_text() {
        let font = ui_font();
        assert_eq!(font.family.as_ref(), UI_FONT_FAMILY);
        assert_eq!(font.fallbacks, Some(ui_font_fallbacks()));
    }

    #[test]
    fn a_tooltip_carries_the_fallbacks() {
        let mut tooltip = new_tooltip("Add to this playlist");
        assert_eq!(
            tooltip.style().text.font_fallbacks,
            Some(ui_font_fallbacks())
        );
    }

    struct Probe(Rc<RefCell<Option<FontFallbacks>>>);

    impl Render for Probe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let painted_fallbacks = self.0.clone();
            div().size_full().child(
                canvas(
                    |_, _, _| (),
                    move |_, _, window, _| {
                        *painted_fallbacks.borrow_mut() = window.text_style().font_fallbacks
                    },
                )
                .size_full(),
            )
        }
    }

    #[gpui_kit::test]
    fn text_in_a_window_opened_with_open_window_inherits_the_fallbacks(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_theme(DEFAULT_THEME, cx);
        });
        let painted_fallbacks = Rc::new(RefCell::new(None));
        let handle = cx.update(|cx| {
            let painted_fallbacks = painted_fallbacks.clone();
            open_window(Default::default(), cx, |_, cx| {
                cx.new(|_| Probe(painted_fallbacks))
            })
            .unwrap()
            .0
        });
        let mut visual = gpui_kit::VisualTestContext::from_window(handle, cx);
        visual.simulate_resize(size(px(400.), px(300.)));
        visual.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(*painted_fallbacks.borrow(), Some(ui_font_fallbacks()));
    }
}
