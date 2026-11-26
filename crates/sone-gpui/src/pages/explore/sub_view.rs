use gpui_kit::*;
use serde_json::Value;

use super::{is_nav_link_section, parse_nav_links, NavLink};
use crate::appearance::{render_tracked_text, DerivedTheme, TypeRole};
use crate::empty_state::EmptyState;
use crate::navigation::{AppView, ViewSelected};
use crate::pages::api;
use crate::pages::item_grid::render_grid_skeleton;
use crate::pages::json::JsonExt;
use crate::pages::load_error::render_load_error;
use crate::pages::loading::{request, LoadState, PageError};
use crate::pages::page::{render_page_container, render_page_root, render_titled_page};
use crate::pages::sections::{build_sections, SectionView};
use crate::pages::view_all::collect_section_items;
use crate::playback::Player;

const SUB_PAGE_SKELETON_COUNT: usize = 12;

pub struct ExploreSubView {
    title: String,
    api_path: String,
    state: LoadState<()>,
    nav_items: Vec<NavLink>,
    sections: Vec<SectionView>,
    _task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
    player: Entity<Player>,
}

impl EventEmitter<ViewSelected> for ExploreSubView {}

impl ExploreSubView {
    pub fn new(
        api_path: String,
        title: String,
        player: Entity<Player>,
        cx: &mut Context<Self>,
    ) -> Self {
        let task = Self::request_page(api_path.clone(), cx);
        Self {
            title,
            api_path,
            state: LoadState::Loading,
            nav_items: Vec::new(),
            sections: Vec::new(),
            _task: Some(task),
            _subscriptions: Vec::new(),
            player,
        }
    }

    fn request_page(api_path: String, cx: &mut Context<Self>) -> Task<()> {
        request(
            cx,
            move |client| api::fetch_page(client, api_path),
            |this, result, cx| this.apply(result, cx),
        )
    }

    fn retry(&mut self, cx: &mut Context<Self>) {
        self.state = LoadState::Loading;
        self._task = Some(Self::request_page(self.api_path.clone(), cx));
        cx.notify();
    }

    fn apply(&mut self, result: Result<Value, PageError>, cx: &mut Context<Self>) {
        match result {
            Err(error) => self.state = LoadState::Failed(error),
            Ok(page) => {
                let sections = page.list("sections");
                let is_all_nav = !sections.is_empty() && sections.iter().all(is_nav_link_section);
                if is_all_nav {
                    self.nav_items = parse_nav_links(&collect_section_items(&page));
                } else {
                    let player = self.player.clone();
                    let (views, subscriptions) =
                        build_sections("explore-sub", sections, None, &player, cx);
                    self.sections = views;
                    self._subscriptions = subscriptions;
                }
                self.state = LoadState::Ready(());
            }
        }
        cx.notify();
    }
}

impl Render for ExploreSubView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let hover_text = theme.text_primary;
        let is_failed = matches!(self.state, LoadState::Failed(_));
        let body = match &self.state {
            LoadState::Loading => {
                render_grid_skeleton(1000., SUB_PAGE_SKELETON_COUNT, &theme).into_any_element()
            }
            LoadState::Failed(error) => render_load_error(
                "Couldn't load this page",
                &error.message,
                "retry",
                None,
                &theme,
                cx,
                |this, cx| this.retry(cx),
            )
            .fill()
            .into_any_element(),
            LoadState::Ready(()) if self.nav_items.is_empty() && self.sections.is_empty() => {
                EmptyState::new("No content found").into_any_element()
            }
            LoadState::Ready(()) if !self.nav_items.is_empty() => div()
                .grid()
                .grid_cols(4)
                .gap_x_10()
                .gap_y_6()
                .children(self.nav_items.iter().enumerate().map(|(index, link)| {
                    let target = link.clone();
                    div()
                        .id(ElementId::NamedInteger("nav-link".into(), index as u64))
                        .text_size(px(15.))
                        .font_weight(TypeRole::LabelLarge.weight())
                        .text_color(theme.text_secondary)
                        .cursor_pointer()
                        .hover(move |style| style.text_color(hover_text))
                        .child(link.title.clone())
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(ViewSelected(AppView::ExplorePage {
                                api_path: target.api_path.clone(),
                                title: target.title.clone(),
                            }))
                        }))
                }))
                .into_any_element(),
            LoadState::Ready(()) => div()
                .children(self.sections.iter().map(SectionView::element))
                .into_any_element(),
        };
        render_titled_page(
            render_page_root(&theme),
            render_page_container().px_6().py_8(),
            div()
                .mb_8()
                .font_weight(TypeRole::HeadlineLarge.emphasized_weight())
                .text_color(theme.text_primary)
                .child(render_tracked_text(&self.title, 32., -0.025)),
            body,
            is_failed,
        )
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AppContext, TestAppContext};

    use super::ExploreSubView;
    use crate::pages::loading::LoadState;
    use crate::pages::test_support::{is_shown, open_page, open_player};

    #[gpui_kit::test]
    fn a_sub_page_loads_behind_twelve_skeleton_cards(cx: &mut TestAppContext) {
        let player = open_player(cx);
        let view = cx.new(|cx| ExploreSubView::new("pages/pop".into(), "Pop".into(), player, cx));
        let cx = open_page(cx, view.clone().into());
        view.update(cx, |view, cx| {
            view.state = LoadState::Loading;
            cx.notify();
        });

        assert!(is_shown(cx, "skeleton-card-11"));
        assert!(!is_shown(cx, "skeleton-card-12"));
    }
}
