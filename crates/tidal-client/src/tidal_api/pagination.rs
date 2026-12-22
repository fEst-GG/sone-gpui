/// TIDAL counts unavailable items in offsets and totals but leaves them out of `items`, so a page
/// can be short or empty while more follow. Advancing by the window never repeats an offset.
pub fn find_next_offset(offset: u32, window: u32, total: u32) -> Option<u32> {
    let next_offset = offset.saturating_add(window);
    (next_offset < total).then_some(next_offset)
}

#[cfg(test)]
mod tests {
    use super::find_next_offset;

    #[test]
    fn a_window_that_reaches_the_total_is_the_last() {
        assert_eq!(find_next_offset(0, 100, 250), Some(100));
        assert_eq!(find_next_offset(100, 100, 250), Some(200));
        assert_eq!(find_next_offset(200, 100, 250), None);
        assert_eq!(find_next_offset(0, 100, 100), None);
        assert_eq!(find_next_offset(0, 100, 0), None);
        assert_eq!(find_next_offset(u32::MAX - 5, 100, u32::MAX), None);
    }
}
