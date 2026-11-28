//! Runtime effect registry.
//!
//! The fixed twelve-stage chain is convenient for the default preset, but a
//! live voice processor should be able to add or remove stages without
//! recompiling. This module keeps one small table of descriptors and builder
//! functions. Each builder creates an independent processor at a requested
//! sample rate; shared handles stay owned by the processor, so the UI talks to
//! a stage only through the engine's existing parameter commands.

use aurivo_dsp::{
    AudioProcessor, Biquad, Compressor, Delay, Distortion, Gain, Modulation, NoiseGate,
    ParametricEq, PeakLimiter, PitchShifter, Reverb, Vocal,
};

/// Static information used to build UI cards for an effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectDescriptor {
    pub name: &'static str,
    pub label: &'static str,
    pub category: &'static str,
}

/// A function that builds a fresh, enabled processor at `sample_rate`.
pub type EffectBuilder = fn(u32) -> Box<dyn AudioProcessor>;

/// Ordered collection of available effects.
#[derive(Clone)]
pub struct EffectRegistry {
    entries: Vec<(EffectDescriptor, EffectBuilder)>,
}

impl Default for EffectRegistry {
    fn default() -> Self {
        Self::with_builtins()
    }
}

impl EffectRegistry {
    /// Empty registry, useful for building a custom table in tests or plugins.
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Registry containing the twelve built-in stages in signal-flow order.
    pub fn with_builtins() -> Self {
        let mut registry = Self {
            entries: Vec::new(),
        };
        registry.register(
            EffectDescriptor {
                name: "gain",
                label: "Input gain",
                category: "Dynamics",
            },
            |_| Box::new(Gain::new(0.0)),
        );
        registry.register(
            EffectDescriptor {
                name: "gate",
                label: "Noise gate",
                category: "Dynamics",
            },
            |sr| Box::new(NoiseGate::new(-40.0, 5.0, 50.0, sr as f32)),
        );
        registry.register(
            EffectDescriptor {
                name: "compressor",
                label: "Compressor",
                category: "Dynamics",
            },
            |sr| Box::new(Compressor::new(-18.0, 3.0, 10.0, 100.0, 2.0, sr as f32)),
        );
        registry.register(
            EffectDescriptor {
                name: "highpass",
                label: "High-pass filter",
                category: "Tone",
            },
            |sr| Box::new(Biquad::new_highpass(80.0, 0.707, sr as f32)),
        );
        registry.register(
            EffectDescriptor {
                name: "delay",
                label: "Delay",
                category: "Time",
            },
            |sr| Box::new(Delay::new(sr)),
        );
        registry.register(
            EffectDescriptor {
                name: "reverb",
                label: "Reverb",
                category: "Time",
            },
            |sr| Box::new(Reverb::new(sr)),
        );
        registry.register(
            EffectDescriptor {
                name: "distortion",
                label: "Distortion",
                category: "Color",
            },
            |sr| Box::new(Distortion::new(sr)),
        );
        registry.register(
            EffectDescriptor {
                name: "modulation",
                label: "Modulation",
                category: "Modulation",
            },
            |sr| Box::new(Modulation::new(sr)),
        );
        registry.register(
            EffectDescriptor {
                name: "eq",
                label: "Parametric EQ",
                category: "Tone",
            },
            |sr| Box::new(ParametricEq::new(sr)),
        );
        registry.register(
            EffectDescriptor {
                name: "pitch",
                label: "Pitch shifter",
                category: "Pitch",
            },
            |sr| Box::new(PitchShifter::new(sr)),
        );
        registry.register(
            EffectDescriptor {
                name: "vocal",
                label: "Vocal FX",
                category: "Vocal",
            },
            |sr| Box::new(Vocal::new(sr)),
        );
        registry.register(
            EffectDescriptor {
                name: "limiter",
                label: "Peak limiter",
                category: "Dynamics",
            },
            |sr| Box::new(PeakLimiter::new(sr)),
        );
        registry
    }

    /// Add a builder. Returns `false` when its name is already registered.
    pub fn register(&mut self, descriptor: EffectDescriptor, builder: EffectBuilder) -> bool {
        if self.entries.iter().any(|(d, _)| d.name == descriptor.name) {
            return false;
        }
        self.entries.push((descriptor, builder));
        true
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn contains(&self, name: &str) -> bool {
        self.entries.iter().any(|(d, _)| d.name == name)
    }

    pub fn descriptors(&self) -> Vec<EffectDescriptor> {
        self.entries.iter().map(|(d, _)| *d).collect()
    }

    /// Descriptors grouped by their category, preserving registration order.
    pub fn categories(&self) -> Vec<(&'static str, Vec<EffectDescriptor>)> {
        let mut out: Vec<(&'static str, Vec<EffectDescriptor>)> = Vec::new();
        for (descriptor, _) in &self.entries {
            let group = out
                .iter_mut()
                .find(|(category, _)| *category == descriptor.category);
            match group {
                Some((_, items)) => items.push(*descriptor),
                None => out.push((descriptor.category, vec![*descriptor])),
            }
        }
        out
    }

    /// Create a processor by name at a specific sample rate.
    pub fn create(&self, name: &str, sample_rate: u32) -> Option<Box<dyn AudioProcessor>> {
        self.entries
            .iter()
            .find(|(d, _)| d.name == name)
            .map(|(_, builder)| builder(sample_rate))
    }

    /// Build a whole chain from a list of names. Unknown names are skipped so
    /// an old preset can still load into a newer build.
    pub fn create_chain(&self, names: &[String], sample_rate: u32) -> Vec<Box<dyn AudioProcessor>> {
        names
            .iter()
            .filter_map(|name| self.create(name, sample_rate))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_registry_has_twelve_unique_effects() {
        let registry = EffectRegistry::with_builtins();
        assert_eq!(registry.len(), 12);
        let descriptors = registry.descriptors();
        for (i, descriptor) in descriptors.iter().enumerate() {
            assert!(registry.contains(descriptor.name));
            assert!(descriptors[i + 1..]
                .iter()
                .all(|other| other.name != descriptor.name));
        }
    }

    #[test]
    fn every_builtin_can_be_created_at_any_rate() {
        let registry = EffectRegistry::with_builtins();
        for descriptor in registry.descriptors() {
            for rate in [8_000u32, 44_100, 48_000, 96_000, 192_000] {
                let mut processor = registry
                    .create(descriptor.name, rate)
                    .unwrap_or_else(|| panic!("{} is missing", descriptor.name));
                assert_eq!(processor.name(), descriptor.name);
                let mut buf = vec![0.0f32; 256];
                processor.process(&mut buf, rate);
                assert!(buf.iter().all(|v| v.is_finite()));
            }
        }
    }

    #[test]
    fn unknown_effects_are_ignored_in_chain_build() {
        let registry = EffectRegistry::with_builtins();
        let names: Vec<String> = ["gain", "unknown", "eq", "limiter"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let processors = registry.create_chain(&names, 48_000);
        assert_eq!(processors.len(), 3);
        assert_eq!(processors[0].name(), "gain");
        assert_eq!(processors[1].name(), "eq");
        assert_eq!(processors[2].name(), "limiter");
        assert!(registry.create("unknown", 48_000).is_none());
    }

    #[test]
    fn registration_rejects_duplicate_names() {
        let mut registry = EffectRegistry::new();
        let descriptor = EffectDescriptor {
            name: "custom",
            label: "Custom",
            category: "Test",
        };
        assert!(registry.register(descriptor, |_| Box::new(Gain::new(0.0))));
        assert!(!registry.register(descriptor, |_| Box::new(Gain::new(0.0))));
        assert_eq!(registry.len(), 1);
    }

    #[test]
    fn categories_preserve_registration_order() {
        let registry = EffectRegistry::with_builtins();
        let categories = registry.categories();
        assert_eq!(categories[0].0, "Dynamics");
        assert_eq!(categories[0].1.len(), 4);
        assert!(categories.iter().any(|(name, _)| *name == "Vocal"));
    }
}
