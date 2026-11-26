use super::AppView;

const MAX_ENTRIES: usize = 50;

struct Entry {
    view: AppView,
    scroll_offset: f32,
}

pub struct NavigationHistory {
    entries: Vec<Entry>,
    index: usize,
}

impl NavigationHistory {
    pub fn new(view: AppView) -> Self {
        Self {
            entries: vec![Entry {
                view,
                scroll_offset: 0.,
            }],
            index: 0,
        }
    }

    pub fn current(&self) -> &AppView {
        &self.entries[self.index].view
    }

    pub fn visited_views(&self) -> impl DoubleEndedIterator<Item = &AppView> {
        self.entries[..=self.index].iter().map(|entry| &entry.view)
    }

    pub fn scroll_offset(&self) -> f32 {
        self.entries[self.index].scroll_offset
    }

    pub fn record_scroll_offset(&mut self, offset: f32) {
        self.entries[self.index].scroll_offset = offset;
    }

    pub fn replace_current(&mut self, view: AppView) {
        self.entries[self.index].view = view;
    }

    pub fn can_go_back(&self) -> bool {
        self.index > 0
    }

    pub fn can_go_forward(&self) -> bool {
        self.index + 1 < self.entries.len()
    }

    pub fn push(&mut self, view: AppView) {
        self.entries.truncate(self.index + 1);
        self.entries.push(Entry {
            view,
            scroll_offset: 0.,
        });
        if self.entries.len() > MAX_ENTRIES {
            self.entries.remove(0);
        }
        self.index = self.entries.len() - 1;
    }

    pub fn go_back(&mut self) -> bool {
        if !self.can_go_back() {
            return false;
        }
        self.index -= 1;
        true
    }

    pub fn go_forward(&mut self) -> bool {
        if !self.can_go_forward() {
            return false;
        }
        self.index += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::NavigationHistory;
    use crate::navigation::AppView;

    fn artist(artist_id: u64) -> AppView {
        AppView::Artist {
            artist_id,
            name: format!("Artist {artist_id}"),
        }
    }

    #[test]
    fn back_and_forward_walk_the_visited_views() {
        let mut history = NavigationHistory::new(AppView::Home);
        history.push(artist(1));
        history.push(AppView::Explore);
        assert!(history.go_back());
        assert_eq!(history.current(), &artist(1));
        assert!(history.go_back());
        assert_eq!(history.current(), &AppView::Home);
        assert!(!history.go_back());
        assert!(history.go_forward());
        assert_eq!(history.current(), &artist(1));
    }

    #[test]
    fn a_new_view_discards_the_forward_entries() {
        let mut history = NavigationHistory::new(AppView::Home);
        history.push(artist(1));
        history.go_back();
        assert!(history.can_go_forward());
        history.push(AppView::Feed);
        assert!(!history.can_go_forward());
        assert!(!history.go_forward());
        assert!(history.go_back());
        assert_eq!(history.current(), &AppView::Home);
    }

    #[test]
    fn each_entry_remembers_its_own_scroll_offset() {
        let mut history = NavigationHistory::new(AppView::Home);
        history.record_scroll_offset(320.);
        history.push(artist(1));
        assert_eq!(history.scroll_offset(), 0.);
        history.record_scroll_offset(75.);
        history.go_back();
        assert_eq!(history.scroll_offset(), 320.);
        history.go_forward();
        assert_eq!(history.scroll_offset(), 75.);
    }

    #[test]
    fn replacing_the_current_view_keeps_the_entry_and_its_scroll_offset() {
        let mut history = NavigationHistory::new(AppView::Home);
        history.push(artist(1));
        history.record_scroll_offset(40.);
        history.replace_current(artist(2));
        assert_eq!(history.current(), &artist(2));
        assert_eq!(history.scroll_offset(), 40.);
        assert!(history.go_back());
        assert!(history.go_forward());
        assert_eq!(history.current(), &artist(2));
    }

    #[test]
    fn the_oldest_entries_are_dropped_past_the_limit() {
        let mut history = NavigationHistory::new(artist(0));
        for id in 1..=60 {
            history.push(artist(id));
        }
        let mut steps = 0;
        while history.go_back() {
            steps += 1;
        }
        assert_eq!(steps, 49);
        assert_eq!(history.current(), &artist(11));
    }
}
