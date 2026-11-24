use tidal_client::tidal_api::TidalTrack;

pub fn is_video(track: &TidalTrack) -> bool {
    track.item_type.as_deref() == Some("video")
}

pub fn next_playable_index(queue: &[TidalTrack], current: usize) -> Option<usize> {
    (current + 1..queue.len()).find(|&index| !is_video(&queue[index]))
}

pub fn previous_playable_index(queue: &[TidalTrack], current: usize) -> Option<usize> {
    (0..current.min(queue.len()))
        .rev()
        .find(|&index| !is_video(&queue[index]))
}

#[cfg(test)]
mod tests {
    use super::{next_playable_index, previous_playable_index};
    use tidal_client::tidal_api::TidalTrack;

    fn make_queue(item_types: &[&str]) -> Vec<TidalTrack> {
        item_types
            .iter()
            .enumerate()
            .map(|(index, item_type)| {
                serde_json::from_value(serde_json::json!({
                    "id": index,
                    "title": "Item",
                    "duration": 1,
                    "itemType": item_type,
                }))
                .unwrap()
            })
            .collect()
    }

    #[test]
    fn videos_are_skipped_in_both_directions() {
        let queue = make_queue(&["track", "video", "video", "track"]);
        assert_eq!(next_playable_index(&queue, 0), Some(3));
        assert_eq!(previous_playable_index(&queue, 3), Some(0));
    }

    #[test]
    fn the_ends_of_the_queue_have_nothing_further() {
        let queue = make_queue(&["track", "video"]);
        assert_eq!(next_playable_index(&queue, 0), None);
        assert_eq!(previous_playable_index(&queue, 0), None);
    }
}
