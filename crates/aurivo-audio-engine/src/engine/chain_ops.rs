use super::*;
use crate::registry;

impl AudioEngine {
    /// Rebuild the effect chain for a newly discovered device sample rate.
    /// Returns the number of processors that were rebuilt.
    pub fn rebuild_chain_for_rate(&self, sample_rate: u32) -> usize {
        match self.chain.lock() {
            Ok(mut chain) => chain.rebuild_at_rate(sample_rate),
            Err(_) => 0,
        }
    }

    /// Names and categories of effects that can be added at runtime.
    pub fn available_effects(&self) -> Vec<registry::EffectDescriptor> {
        registry::EffectRegistry::with_builtins().descriptors()
    }

    /// Add an effect from the registry at the current chain rate. Returns
    /// `false` for unknown effects and for names already present in the chain.
    pub fn add_effect(&mut self, name: &str) -> bool {
        let Ok(mut chain) = self.chain.lock() else {
            return false;
        };
        if chain.index(name).is_some() {
            return false;
        }
        let rate = chain.sample_rate();
        let Some(processor) = registry::EffectRegistry::with_builtins().create(name, rate) else {
            return false;
        };
        chain.add(name, processor)
    }

    pub fn effect_names(&self) -> Vec<String> {
        self.chain.lock().map(|c| c.names()).unwrap_or_default()
    }

    pub fn effect_enabled(&self, name: &str) -> bool {
        self.chain.lock().map(|c| c.enabled(name)).unwrap_or(false)
    }

    pub fn set_effect_enabled(&self, name: &str, enabled: bool) -> bool {
        self.chain
            .lock()
            .map(|mut c| c.set_enabled(name, enabled))
            .unwrap_or(false)
    }

    pub fn remove_effect(&self, name: &str) -> bool {
        self.chain
            .lock()
            .map(|mut c| c.remove(name))
            .unwrap_or(false)
    }

    pub fn move_effect(&self, name: &str, delta: i32) -> bool {
        self.chain
            .lock()
            .map(|mut c| c.move_by(name, delta as isize))
            .unwrap_or(false)
    }

    pub fn reorder_effects(&self, names: &[String]) -> bool {
        self.chain
            .lock()
            .map(|mut c| c.reorder(names))
            .unwrap_or(false)
    }
}
