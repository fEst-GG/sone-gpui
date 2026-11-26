use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;

use super::api;
use super::horizontal_scroll::HorizontalScroll;
use super::item;
use super::json::JsonExt;
use super::load_error::render_load_error;
use super::loading::{request, LoadState, PageError};
use super::page::{animate_pulse, render_page_container, render_page_root, render_titled_page};
use crate::appearance::{render_tracked_text, DerivedTheme, TypeRole};
use crate::empty_state::EmptyState;
use crate::navigation::{AppView, ViewSelected};

mod pills;
mod sub_view;

pub use sub_view::ExploreSubView;

const EXPLORE_PATH: &str = "pages/explore";

#[derive(Debug, Clone, PartialEq)]
pub struct NavLink {
    pub title: String,
    pub api_path: String,
    pub icon: Option<String>,
}

fn name_after_api_path(api_path: &str) -> String {
    let slug = api_path.rsplit('/').next().unwrap_or_default();
    slug.split('_')
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut letters = word.chars();
            letters
                .next()
                .map(|first| first.to_uppercase().chain(letters).collect::<String>())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn parse_nav_links(items: &[Value]) -> Vec<NavLink> {
    items
        .iter()
        .filter_map(|link| {
            let api_path = link.text("apiPath")?;
            let title = match item::title(link) {
                title if title.is_empty() => name_after_api_path(api_path),
                title => title,
            };
            Some(NavLink {
                title,
                api_path: api_path.to_string(),
                icon: link.text("icon").map(str::to_string),
            })
        })
        .collect()
}

pub fn is_nav_link_section(section: &Value) -> bool {
    let section_type = section.text("sectionType");
    if matches!(section_type, Some("PAGE_LINKS_CLOUD" | "PAGE_LINKS")) {
        return true;
    }
    section.list("items").first().is_some_and(|first| {
        first.get("apiPath").is_some() && first.get("uuid").is_none() && first.get("id").is_none()
    })
}

fn pick_icon(title: &str) -> &'static str {
    match title {
        "New" => "icons/calendar.svg",
        "Top" => "icons/trophy.svg",
        "Videos" => "icons/square-play.svg",
        "HiRes" => "icons/chart-no-axes-column.svg",
        "Clean Content" => "icons/shield-check.svg",
        "Staff Picks" => "icons/star.svg",
        "Creator Hub" => "icons/users.svg",
        _ => "icons/music.svg",
    }
}

struct PillSection {
    title: String,
    api_path: Option<String>,
    links: Vec<NavLink>,
    scroll: HorizontalScroll,
}

pub struct ExploreView {
    state: LoadState<()>,
    pills: Vec<PillSection>,
    icons: Vec<NavLink>,
    _task: Option<Task<()>>,
}

impl EventEmitter<ViewSelected> for ExploreView {}

impl ExploreView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            state: LoadState::Loading,
            pills: Vec::new(),
            icons: Vec::new(),
            _task: Some(Self::request_page(cx)),
        }
    }

    fn request_page(cx: &mut Context<Self>) -> Task<()> {
        request(
            cx,
            |client| api::fetch_page(client, EXPLORE_PATH.to_string()),
            |this, result, cx| this.apply(result, cx),
        )
    }

    fn retry(&mut self, cx: &mut Context<Self>) {
        self.state = LoadState::Loading;
        self._task = Some(Self::request_page(cx));
        cx.notify();
    }

    fn apply(&mut self, result: Result<Value, PageError>, cx: &mut Context<Self>) {
        match result {
            Err(error) => self.state = LoadState::Failed(error),
            Ok(page) => {
                let sections = page.list("sections");
                let has_items = |section: &Value| !section.list("items").is_empty();
                for section in sections {
                    let title = section.text("title").unwrap_or_default();
                    let section_type = section.text("sectionType");
                    if !has_items(section) {
                        continue;
                    }
                    let links = parse_nav_links(section.list("items"));
                    let is_icon = section
                        .list("items")
                        .iter()
                        .any(|link| link.get("icon").is_some());
                    if section_type == Some("PAGE_LINKS") && is_icon && self.icons.is_empty() {
                        self.icons = links;
                    } else if (section_type == Some("PAGE_LINKS_CLOUD") && !title.is_empty())
                        || (title.is_empty() && !is_icon)
                    {
                        self.pills.push(PillSection {
                            title: title.to_string(),
                            api_path: section.text("apiPath").map(str::to_string),
                            links,
                            scroll: HorizontalScroll::new(),
                        });
                    }
                }
                self.state = LoadState::Ready(());
            }
        }
        cx.notify();
    }

    fn open(&mut self, link: &NavLink, cx: &mut Context<Self>) {
        cx.emit(ViewSelected(AppView::ExplorePage {
            api_path: link.api_path.clone(),
            title: link.title.clone(),
        }));
    }
}

fn render_skeleton(theme: &DerivedTheme) -> Div {
    div().flex().flex_col().gap_10().children((0..3).map(|_| {
        div()
            .child(animate_pulse(
                div()
                    .w(px(128.))
                    .h(px(28.))
                    .rounded(px(4.))
                    .mb_4()
                    .bg(theme.bg_surface_hover),
            ))
            .child(div().flex().gap_3().children((0..8).map(|_| {
                animate_pulse(
                    div()
                        .w(px(128.))
                        .h(px(44.))
                        .flex_shrink_0()
                        .rounded_lg()
                        .bg(theme.bg_surface_hover),
                )
            })))
    }))
}

impl Render for ExploreView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let is_failed = matches!(self.state, LoadState::Failed(_));
        let body = match &self.state {
            LoadState::Loading => render_skeleton(&theme).into_any_element(),
            LoadState::Failed(error) => render_load_error(
                "Failed to load content",
                &error.message,
                "retry",
                None,
                &theme,
                cx,
                |this, cx| this.retry(cx),
            )
            .fill()
            .into_any_element(),
            LoadState::Ready(()) if self.pills.is_empty() && self.icons.is_empty() => {
                EmptyState::new("No categories found").into_any_element()
            }
            LoadState::Ready(()) => {
                let sections: Vec<AnyElement> = (0..self.pills.len())
                    .map(|index| {
                        self.render_pill_section(index, &theme, cx)
                            .into_any_element()
                    })
                    .collect();
                div()
                    .flex()
                    .flex_col()
                    .gap_10()
                    .children(sections)
                    .when(!self.icons.is_empty(), |this| {
                        this.child(self.render_icon_grid(&theme, cx))
                    })
                    .into_any_element()
            }
        };
        render_titled_page(
            render_page_root(&theme),
            render_page_container().px_8().py_10(),
            div()
                .mb_10()
                .font_weight(TypeRole::HeadlineLarge.emphasized_weight())
                .text_color(theme.text_primary)
                .child(render_tracked_text("Explore", 32., -0.025)),
            body,
            is_failed,
        )
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AppContext, TestAppContext};
    use serde_json::json;

    use super::{is_nav_link_section, parse_nav_links, ExploreView};
    use crate::pages::test_support::{open_page, open_player, read_bounds};

    #[test]
    fn navigation_sections_are_told_apart_from_media_sections() {
        assert!(is_nav_link_section(
            &json!({ "sectionType": "PAGE_LINKS_CLOUD", "items": [] })
        ));
        assert!(is_nav_link_section(
            &json!({ "items": [{ "apiPath": "pages/x", "title": "Pop" }] })
        ));
        assert!(!is_nav_link_section(
            &json!({ "items": [{ "apiPath": "x", "id": 4 }] })
        ));
        assert!(!is_nav_link_section(
            &json!({ "sectionType": "ALBUM_LIST", "items": [{ "id": 1 }] })
        ));
    }

    #[test]
    fn nav_links_need_an_api_path() {
        let links = parse_nav_links(&[
            json!({ "title": "Pop", "apiPath": "pages/pop", "icon": "i" }),
            json!({ "title": "Dead" }),
        ]);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].api_path, "pages/pop");
    }

    #[test]
    fn an_untitled_nav_link_is_named_after_its_api_path() {
        let links = parse_nav_links(&[json!({
            "title": "", "icon": null, "apiPath": "pages/social_justice", "imageId": null
        })]);
        assert_eq!(links[0].title, "Social Justice");
    }

    #[gpui_kit::test]
    fn a_genre_pill_is_as_tall_as_the_web_pill(cx: &mut TestAppContext) {
        open_player(cx);
        let view = cx.new(ExploreView::new);
        let cx = open_page(cx, view.clone().into());
        let page = json!({ "sections": [{
            "title": "Genres",
            "sectionType": "PAGE_LINKS_CLOUD",
            "items": [{ "title": "Pop", "apiPath": "pages/genre_pop" }]
        }] });
        view.update(cx, |view, cx| view.apply(Ok(page), cx));

        let pill = read_bounds(cx, "pill-0-0");

        assert_eq!(f32::from(pill.size.height), 47.);
    }
}
