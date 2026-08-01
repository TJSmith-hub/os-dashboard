use std::time::Duration;

const MAX_BACKOFF_SECS: u64 = 60;

/// Exponential retry delay for transiently-failing providers: 1, 2, 4 … 60 s.
#[derive(Debug, Clone)]
pub struct Backoff {
    next_secs: u64,
}

impl Backoff {
    pub fn new() -> Self {
        Backoff { next_secs: 1 }
    }

    pub fn next_delay(&mut self) -> Duration {
        let d = Duration::from_secs(self.next_secs);
        self.next_secs = (self.next_secs * 2).min(MAX_BACKOFF_SECS);
        d
    }

    pub fn reset(&mut self) {
        self.next_secs = 1;
    }
}

impl Default for Backoff {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn doubles_from_one_second_and_caps_at_sixty() {
        let mut b = Backoff::new();
        let secs: Vec<u64> = (0..9).map(|_| b.next_delay().as_secs()).collect();
        assert_eq!(secs, vec![1, 2, 4, 8, 16, 32, 60, 60, 60]);
    }

    #[test]
    fn reset_returns_to_the_first_delay() {
        let mut b = Backoff::new();
        b.next_delay();
        b.next_delay();
        b.reset();
        assert_eq!(b.next_delay(), Duration::from_secs(1));
    }
}
