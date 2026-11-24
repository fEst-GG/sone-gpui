use std::time::{SystemTime, UNIX_EPOCH};

pub trait Random {
    fn next_below(&mut self, bound: usize) -> usize;

    fn shuffle<T>(&mut self, mut items: Vec<T>) -> Vec<T>
    where
        Self: Sized,
    {
        for index in (1..items.len()).rev() {
            let other = self.next_below(index + 1);
            items.swap(index, other);
        }
        items
    }
}

pub struct SystemRandom(u64);

impl SystemRandom {
    pub fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64;
        Self(nanos | 1)
    }
}

impl Default for SystemRandom {
    fn default() -> Self {
        Self::new()
    }
}

impl Random for SystemRandom {
    fn next_below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % bound.max(1) as u64) as usize
    }
}
