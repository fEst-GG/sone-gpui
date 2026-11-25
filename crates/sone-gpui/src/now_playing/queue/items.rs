pub const ROW_HEIGHT: f32 = 56.;
pub const DIVIDER_HEIGHT: f32 = 52.;
pub const HEADING_HEIGHT: f32 = 19.5;
const HEADING_GAP: f32 = 12.;
const SECTION_GAP: f32 = 24.;
const EDGE_PADDING: f32 = 16.;
const HISTORY_ROW_GAP: f32 = 2.;
const EMPTY_HEIGHT: f32 = 201.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueItem {
    HistoryHeading,
    HistoryRow(usize),
    NowPlayingHeading,
    NowPlayingRow,
    NextHeading,
    Row(usize),
    Divider,
    Empty,
    Footer,
}

pub struct QueueCounts {
    pub history: usize,
    pub has_current: bool,
    pub manual: usize,
    pub context: usize,
}

pub fn build_items(counts: &QueueCounts) -> Vec<QueueItem> {
    let mut items = Vec::new();
    if counts.history > 0 {
        items.push(QueueItem::HistoryHeading);
        items.extend((0..counts.history).map(QueueItem::HistoryRow));
    }
    if counts.has_current {
        items.push(QueueItem::NowPlayingHeading);
        items.push(QueueItem::NowPlayingRow);
    }
    let queued_count = counts.manual + counts.context;
    if queued_count > 0 {
        items.push(QueueItem::NextHeading);
        let has_divider = counts.manual > 0 && counts.context > 0;
        for index in 0..queued_count {
            if has_divider && index == counts.manual {
                items.push(QueueItem::Divider);
            }
            items.push(QueueItem::Row(index));
        }
    }
    if queued_count == 0 && !counts.has_current {
        items.push(QueueItem::Empty);
    }
    items.push(QueueItem::Footer);
    items
}

pub fn measure_items(items: &[QueueItem]) -> Vec<f32> {
    let mut heights = Vec::with_capacity(items.len());
    let mut is_first = true;
    let mut history_len = 0;
    for item in items {
        if matches!(item, QueueItem::HistoryRow(_)) {
            history_len += 1;
        }
    }
    for item in items {
        let top_padding = if is_first { EDGE_PADDING } else { SECTION_GAP };
        let height = match item {
            QueueItem::HistoryHeading | QueueItem::NowPlayingHeading | QueueItem::NextHeading => {
                top_padding + HEADING_HEIGHT + HEADING_GAP
            }
            QueueItem::HistoryRow(index) if index + 1 < history_len => ROW_HEIGHT + HISTORY_ROW_GAP,
            QueueItem::HistoryRow(_) | QueueItem::NowPlayingRow | QueueItem::Row(_) => ROW_HEIGHT,
            QueueItem::Divider => DIVIDER_HEIGHT,
            QueueItem::Empty => top_padding + EMPTY_HEIGHT,
            QueueItem::Footer => EDGE_PADDING,
        };
        heights.push(height);
        is_first = false;
    }
    heights
}

pub fn find_item_at(heights: &[f32], offset: f32) -> Option<usize> {
    if offset < 0. {
        return None;
    }
    let mut top = 0.;
    for (index, height) in heights.iter().enumerate() {
        top += height;
        if offset < top {
            return Some(index);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{build_items, find_item_at, measure_items, QueueCounts, QueueItem};

    fn make_counts(
        history: usize,
        has_current: bool,
        manual: usize,
        context: usize,
    ) -> QueueCounts {
        QueueCounts {
            history,
            has_current,
            manual,
            context,
        }
    }

    #[test]
    fn the_divider_sits_between_the_manual_and_the_context_rows_only() {
        let items = build_items(&make_counts(0, true, 2, 2));
        let position = items.iter().position(|item| *item == QueueItem::Divider);
        assert_eq!(
            position.map(|index| items[index - 1]),
            Some(QueueItem::Row(1))
        );
        assert_eq!(
            position.map(|index| items[index + 1]),
            Some(QueueItem::Row(2))
        );
        for (manual, context) in [(0, 3), (3, 0)] {
            let items = build_items(&make_counts(0, true, manual, context));
            assert!(!items.contains(&QueueItem::Divider));
        }
    }

    #[test]
    fn an_empty_queue_without_a_track_shows_the_empty_state() {
        assert!(build_items(&make_counts(0, false, 0, 0)).contains(&QueueItem::Empty));
        assert!(!build_items(&make_counts(0, true, 0, 0)).contains(&QueueItem::Empty));
    }

    #[test]
    fn the_heights_follow_the_flow_of_the_sections() {
        let items = build_items(&make_counts(2, true, 1, 1));
        let heights = measure_items(&items);
        assert_eq!(heights[0], 16. + 19.5 + 12.);
        assert_eq!(heights[1], 58.);
        assert_eq!(heights[2], 56.);
        assert_eq!(heights[3], 24. + 19.5 + 12.);
        let divider = items
            .iter()
            .position(|item| *item == QueueItem::Divider)
            .unwrap();
        assert_eq!(heights[divider], 52.);
        assert_eq!(*heights.last().unwrap(), 16.);
    }

    #[test]
    fn an_offset_belongs_to_the_item_that_covers_it() {
        let heights = [10., 20., 30.];
        assert_eq!(find_item_at(&heights, 0.), Some(0));
        assert_eq!(find_item_at(&heights, 9.9), Some(0));
        assert_eq!(find_item_at(&heights, 10.), Some(1));
        assert_eq!(find_item_at(&heights, 59.9), Some(2));
        assert_eq!(find_item_at(&heights, 60.), None);
        assert_eq!(find_item_at(&heights, -1.), None);
    }
}
