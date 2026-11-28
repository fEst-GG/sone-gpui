use std::collections::VecDeque;

#[derive(Default)]
pub(crate) struct ReplayBuffer {
    bytes: VecDeque<u8>,
    capacity_bytes: usize,
}

impl ReplayBuffer {
    pub(crate) fn has_capacity(&self) -> bool {
        self.capacity_bytes > 0
    }

    pub(crate) fn set_capacity(&mut self, capacity_bytes: usize) {
        self.capacity_bytes = capacity_bytes;
    }

    pub(crate) fn record(&mut self, bytes: &[u8]) {
        self.bytes.extend(bytes);
        let excess = self.bytes.len().saturating_sub(self.capacity_bytes);
        self.bytes.drain(..excess);
    }

    pub(crate) fn take_tail(&mut self, len: usize) -> Vec<u8> {
        let start = self.bytes.len().saturating_sub(len);
        let tail = self.bytes.range(start..).copied().collect();
        self.bytes.clear();
        tail
    }
}

pub(crate) struct PendingReplay {
    pub(crate) generation: u64,
    pub(crate) bytes: Vec<u8>,
}

#[derive(Default)]
pub(crate) struct VideoReplay {
    pub(crate) history: ReplayBuffer,
    pub(crate) pending: Option<PendingReplay>,
}

pub(crate) fn sync_video_replay(replay: &mut Option<VideoReplay>, is_video_active: bool) {
    match is_video_active {
        true => {
            replay.get_or_insert_with(VideoReplay::default);
        }
        false => *replay = None,
    }
}

#[cfg(test)]
mod tests {
    use super::{sync_video_replay, PendingReplay, ReplayBuffer};

    #[test]
    fn the_tail_is_the_newest_bytes_within_the_capacity() {
        let mut replay = ReplayBuffer::default();
        replay.set_capacity(6);
        replay.record(&[1, 2, 3, 4]);
        replay.record(&[5, 6, 7, 8]);

        assert_eq!(replay.take_tail(4), [5, 6, 7, 8]);
        assert!(replay.take_tail(4).is_empty());
    }

    #[test]
    fn a_tail_longer_than_the_history_is_all_of_it() {
        let mut replay = ReplayBuffer::default();
        replay.set_capacity(6);
        replay.record(&[1, 2, 3, 4, 5, 6, 7, 8]);

        assert_eq!(replay.take_tail(100), [3, 4, 5, 6, 7, 8]);
    }

    #[test]
    fn only_a_video_session_keeps_a_replay() {
        let mut replay = None;
        sync_video_replay(&mut replay, false);
        assert!(replay.is_none());

        sync_video_replay(&mut replay, true);
        replay.as_mut().unwrap().pending = Some(PendingReplay {
            generation: 3,
            bytes: vec![1],
        });
        sync_video_replay(&mut replay, true);
        assert!(replay
            .as_ref()
            .is_some_and(|replay| replay.pending.is_some()));

        sync_video_replay(&mut replay, false);
        assert!(replay.is_none());
    }
}
