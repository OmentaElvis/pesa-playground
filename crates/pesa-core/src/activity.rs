use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

/// Tracks in-flight background work owned by a runtime instance.
///
/// Guards are created before spawning background tasks so work is visible to
/// idle checks before the spawning request returns, and are released when the
/// task finishes or is dropped.
#[derive(Clone, Debug, Default)]
pub struct ActivityTracker {
    active: Arc<AtomicUsize>,
}

impl ActivityTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn begin(&self) -> ActivityGuard {
        self.active.fetch_add(1, Ordering::SeqCst);
        ActivityGuard {
            active: Arc::clone(&self.active),
        }
    }

    pub fn active(&self) -> usize {
        self.active.load(Ordering::SeqCst)
    }
}

#[derive(Debug)]
pub struct ActivityGuard {
    active: Arc<AtomicUsize>,
}

impl Drop for ActivityGuard {
    fn drop(&mut self) {
        let mut current = self.active.load(Ordering::SeqCst);
        loop {
            let next = current.saturating_sub(1);
            match self.active.compare_exchange_weak(
                current,
                next,
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => break,
                Err(value) => current = value,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_nested_guards() {
        let tracker = ActivityTracker::new();
        assert_eq!(tracker.active(), 0);

        let first = tracker.begin();
        let second = tracker.begin();
        assert_eq!(tracker.active(), 2);

        drop(first);
        assert_eq!(tracker.active(), 1);

        drop(second);
        assert_eq!(tracker.active(), 0);
    }
}
