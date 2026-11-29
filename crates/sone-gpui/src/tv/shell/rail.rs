use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{is_same_root, TvShell, RAIL_WIDTH_PX};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::navigation::AppView;
use crate::tv::focus::FocusTarget;
use crate::tv::mode::TvMode;

const ITEM_HEIGHT_PX: f32 = 56.;

#[derive(Clone, Copy, PartialEq, Eq)]
enum RailEntry {
    Home,
    Explore,
    Feed,
    Library,
    Search,
    NowPlaying,
    Exit,
}

const ROOT_ENTRIES: [RailEntry; 4] = [
    RailEntry::Explore,
    RailEntry::Feed,
    RailEntry::Library,
    RailEntry::Search,
];

impl RailEntry {
    fn id(self) -> &'static str {
        match self {
            RailEntry::Home => "tv-rail-home",
            RailEntry::Explore => "tv-rail-explore",
            RailEntry::Feed => "tv-rail-feed",
            RailEntry::Library => "tv-rail-library",
            RailEntry::Search => "tv-rail-search",
            RailEntry::NowPlaying => "tv-rail-now-playing",
            RailEntry::Exit => "tv-rail-exit",
        }
    }

    fn label(self) -> &'static str {
        match self {
            RailEntry::Home => "Home",
            RailEntry::Explore => "Explore",
            RailEntry::Feed => "Feed",
            RailEntry::Library => "Your Library",
            RailEntry::Search => "Search",
            RailEntry::NowPlaying => "Now Playing",
            RailEntry::Exit => "Exit TV mode",
        }
    }

    fn root_view(self) -> Option<AppView> {
        match self {
            RailEntry::Explore => Some(AppView::Explore),
            RailEntry::Feed => Some(AppView::Feed),
            RailEntry::Library => Some(AppView::Library),
            RailEntry::Search => Some(AppView::Search {
                query: String::new(),
                tab: None,
            }),
            RailEntry::Home | RailEntry::NowPlaying | RailEntry::Exit => None,
        }
    }

    fn icon(self) -> &'static str {
        match self {
            RailEntry::Home => "icons/house.svg",
            RailEntry::Explore => "icons/compass.svg",
            RailEntry::Feed => "icons/bell.svg",
            RailEntry::Library => "icons/library.svg",
            RailEntry::Search => "icons/search.svg",
            RailEntry::NowPlaying => "icons/disc-3.svg",
            RailEntry::Exit => "icons/log-out.svg",
        }
    }
}

impl TvShell {
    pub(super) fn render_rail(
        &self,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let current_root = self.current_root();
        let current_entry = match self.is_now_playing_open {
            true => RailEntry::NowPlaying,
            false => ROOT_ENTRIES
                .into_iter()
                .find(|entry| {
                    let view = entry.root_view();
                    view.zip(current_root)
                        .is_some_and(|(view, root)| is_same_root(root, &view))
                })
                .unwrap_or(RailEntry::Home),
        };
        let items = [
            RailEntry::Home,
            RailEntry::Explore,
            RailEntry::Feed,
            RailEntry::Library,
            RailEntry::Search,
            RailEntry::NowPlaying,
            RailEntry::Exit,
        ]
        .map(|entry| {
            let is_current = entry == current_entry;
            let color = if is_current {
                theme.accent
            } else {
                theme.text_secondary
            };
            let content = div()
                .h(px(ITEM_HEIGHT_PX))
                .px(px(20.))
                .flex()
                .items_center()
                .gap_4()
                .rounded(px(12.))
                .when(is_current, |this| this.bg(theme.hl_faint))
                .text_color(color)
                .child(
                    svg()
                        .path(entry.icon())
                        .size(px(26.))
                        .flex_shrink_0()
                        .text_color(color),
                )
                .child(
                    div()
                        .text_size(px(18.))
                        .font_weight(TypeRole::LabelLarge.emphasized_weight())
                        .whitespace_nowrap()
                        .child(entry.label()),
                );
            let shell = cx.entity().downgrade();
            FocusTarget::new(&self.ring, entry.id(), content)
                .group("tv-rail")
                .with_side()
                .with_entry(is_current)
                .rounded(px(12.))
                .on_press(move |_, cx| match entry {
                    RailEntry::Home => {
                        shell.update(cx, |shell, cx| shell.show_home(cx)).ok();
                    }
                    RailEntry::Explore
                    | RailEntry::Feed
                    | RailEntry::Library
                    | RailEntry::Search => {
                        if let Some(view) = entry.root_view() {
                            shell.update(cx, |shell, cx| shell.show_root(view, cx)).ok();
                        }
                    }
                    RailEntry::NowPlaying => {
                        shell
                            .update(cx, |shell, cx| shell.show_now_playing(cx))
                            .ok();
                    }
                    RailEntry::Exit => {
                        TvMode::global(cx).update(cx, |mode, cx| mode.set_on(false, cx));
                    }
                })
        });
        div()
            .debug_selector(|| "tv-rail".into())
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .w(px(RAIL_WIDTH_PX))
            .py(px(48.))
            .px(px(12.))
            .flex()
            .flex_col()
            .gap_2()
            .bg(theme.bg_sidebar)
            .children(items)
    }
}
