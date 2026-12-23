//! When motion triggers photos. Times are milliseconds since boot.

/// Lets motion through at most once per interval.
#[derive(Debug, Clone, Copy)]
pub struct Cooldown {
    interval_ms: u64,
    last: Option<u64>,
}

impl Cooldown {
    /// A cooldown that lets the first motion through.
    #[must_use]
    pub const fn new(interval_ms: u64) -> Self {
        Self {
            interval_ms,
            last: None,
        }
    }

    /// Whether motion at `now` may trigger; starts the interval if so.
    pub fn trigger(&mut self, now: u64) -> bool {
        if self
            .last
            .is_some_and(|last| now.saturating_sub(last) < self.interval_ms)
        {
            return false;
        }
        self.last = Some(now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cooldown() {
        let mut c = Cooldown::new(30_000);
        assert!(c.trigger(5));
        assert!(!c.trigger(6));
        assert!(!c.trigger(30_004));
        assert!(c.trigger(30_005));
        assert!(!c.trigger(60_004));
        assert!(c.trigger(90_000));
    }
}
