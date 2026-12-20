use super::*;

impl AudioEngine {
    /// Save the current state as an undo checkpoint.
    pub fn push_history(&self) -> bool {
        match self.history.lock() {
            Ok(mut history) => {
                history.push(self.state());
                true
            }
            Err(_) => false,
        }
    }

    pub fn undo(&self) -> bool {
        let current = self.state();
        let previous = match self.history.lock() {
            Ok(mut history) => history.undo(current),
            Err(_) => return false,
        };
        if let Some(state) = previous {
            self.apply_state(&state);
            true
        } else {
            false
        }
    }

    pub fn redo(&self) -> bool {
        let current = self.state();
        let next = match self.history.lock() {
            Ok(mut history) => history.redo(current),
            Err(_) => return false,
        };
        if let Some(state) = next {
            self.apply_state(&state);
            true
        } else {
            false
        }
    }

    pub fn can_undo(&self) -> bool {
        self.history.lock().map(|h| h.can_undo()).unwrap_or(false)
    }

    pub fn can_redo(&self) -> bool {
        self.history.lock().map(|h| h.can_redo()).unwrap_or(false)
    }

    /// Resize the undo/redo history at runtime; returns the effective limit.
    pub fn set_history_limit(&self, limit: usize) -> usize {
        match self.history.lock() {
            Ok(mut history) => {
                history.set_limit(limit);
                history.limit()
            }
            Err(_) => 0,
        }
    }

    pub fn history_limit(&self) -> usize {
        self.history
            .lock()
            .map(|h| h.limit())
            .unwrap_or(crate::history::DEFAULT_HISTORY_LIMIT)
    }

    /// Store the current state in A/B slot 0 or 1.
    pub fn ab_store(&self, slot: usize) -> bool {
        match self.ab_compare.lock() {
            Ok(mut ab) => ab.store(slot, self.state()),
            Err(_) => false,
        }
    }

    pub fn ab_select(&self, slot: usize) -> bool {
        match self.ab_compare.lock() {
            Ok(mut ab) => {
                if !ab.set_active(slot) {
                    return false;
                }
                if let Some(state) = ab.current() {
                    self.apply_state(&state);
                }
                true
            }
            Err(_) => false,
        }
    }

    pub fn ab_set_crossfade(&self, value: f32) -> bool {
        match self.ab_compare.lock() {
            Ok(mut ab) => {
                ab.set_crossfade(value);
                if let Some(state) = ab.current() {
                    self.apply_state(&state);
                }
                true
            }
            Err(_) => false,
        }
    }

    pub fn ab_state(&self) -> (usize, f32) {
        self.ab_compare
            .lock()
            .map(|ab| (ab.active_slot(), ab.crossfade()))
            .unwrap_or((0, 0.0))
    }
}
