use std::rc::Rc;

use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole};
use crate::navigation::AppView;

pub const TAB_BAR_HEIGHT: f32 = 56.;

type SelectHandler = Rc<dyn Fn(&NavigationTab, &mut Window, &mut App)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavigationTab {
    Home,
    Explore,
    Search,
    Library,
}

impl NavigationTab {
    const ALL: [Self; 4] = [Self::Home, Self::Explore, Self::Search, Self::Library];

    pub fn for_history<'a>(visited_views: impl DoubleEndedIterator<Item = &'a AppView>) -> Self {
        visited_views
            .rev()
            .find_map(Self::for_view)
            .unwrap_or(Self::Home)
    }

    fn for_view(view: &AppView) -> Option<Self> {
        match view {
            AppView::Home | AppView::Feed => Some(Self::Home),
            AppView::Explore => Some(Self::Explore),
            AppView::Search { .. } => Some(Self::Search),
            AppView::Library => Some(Self::Library),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Explore => "Explore",
            Self::Search => "Search",
            Self::Library => "Library",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Home => "icons/house.svg",
            Self::Explore => "icons/compass.svg",
            Self::Search => "icons/search.svg",
            Self::Library => "icons/library.svg",
        }
    }
}

#[derive(IntoElement)]
pub struct TabBar {
    active_tab: NavigationTab,
    on_select: Option<SelectHandler>,
}

impl TabBar {
    pub fn new(active_tab: NavigationTab) -> Self {
        Self {
            active_tab,
            on_select: None,
        }
    }

    pub fn on_select(
        mut self,
        handler: impl Fn(&NavigationTab, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for TabBar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let hover_color = theme.text_primary;
        let items = NavigationTab::ALL.into_iter().map(|tab| {
            let is_active = tab == self.active_tab;
            let state = if is_active { "active" } else { "idle" };
            let label = tab.label();
            let selector = format!("tab-bar-{}-{state}", label.to_lowercase());
            let group = SharedString::from(format!("tab-bar-{label}"));
            let color = if is_active {
                theme.text_primary
            } else {
                theme.text_muted
            };
            let on_select = self.on_select.clone();
            div()
                .id(group.clone())
                .debug_selector(|| selector)
                .group(group.clone())
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(2.))
                .cursor_pointer()
                .text_color(color)
                .hover(move |style| style.text_color(hover_color))
                .child(
                    svg()
                        .path(tab.icon())
                        .size(px(22.))
                        .text_color(color)
                        .group_hover(group, move |style| style.text_color(hover_color)),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .line_height(px(16.))
                        .font_weight(TypeRole::LabelMedium.weight())
                        .child(label),
                )
                .on_click(move |_, window, cx| {
                    if let Some(handler) = &on_select {
                        handler(&tab, window, cx);
                    }
                })
        });
        div()
            .debug_selector(|| "tab-bar".to_string())
            .w_full()
            .h(px(TAB_BAR_HEIGHT))
            .flex_shrink_0()
            .flex()
            .bg(theme.bg_overlay)
            .border_t_1()
            .border_color(theme.border_subtle)
            .children(items)
    }
}

#[cfg(test)]
mod tests {
    use super::NavigationTab;
    use crate::navigation::AppView;

    fn make_artist_view() -> AppView {
        AppView::Artist {
            artist_id: 1,
            name: "Artist".into(),
        }
    }

    #[test]
    fn a_page_belongs_to_the_tab_of_the_last_tab_view_before_it() {
        let search = AppView::Search {
            query: "road".into(),
            tab: None,
        };
        let cases = [
            (
                vec![AppView::NotFound, make_artist_view()],
                NavigationTab::Home,
            ),
            (
                vec![AppView::Explore, make_artist_view(), make_artist_view()],
                NavigationTab::Explore,
            ),
            (
                vec![AppView::Library, search, make_artist_view()],
                NavigationTab::Search,
            ),
            (vec![AppView::Explore, AppView::Feed], NavigationTab::Home),
            (
                vec![AppView::Home, AppView::Library],
                NavigationTab::Library,
            ),
        ];
        for (visited_views, expected) in cases {
            assert_eq!(
                NavigationTab::for_history(visited_views.iter()),
                expected,
                "{visited_views:?}"
            );
        }
    }
}
