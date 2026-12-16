//! Integration tests for the runtime effect registry.

use aurivo_audio_engine::chain::EffectChain;
use aurivo_audio_engine::registry::EffectRegistry;
use aurivo_audio_engine::AudioEngine;

#[test]
fn registry_builds_a_custom_chain() {
    let registry = EffectRegistry::with_builtins();
    let names: Vec<String> = ["gain", "compressor", "eq", "limiter"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let processors = registry.create_chain(&names, 44_100);
    assert_eq!(processors.len(), names.len());

    let mut chain = EffectChain::new(44_100);
    for (name, processor) in names.iter().zip(processors) {
        chain.add(name, processor);
    }
    assert_eq!(chain.names(), names);
    let mut buf = vec![0.1f32; 512];
    chain.process(&mut buf);
    assert!(buf.iter().all(|v| v.is_finite()));
}

#[test]
fn engine_exposes_registry_and_reports_unknown_effects() {
    let mut engine = AudioEngine::new();
    assert_eq!(engine.available_effects().len(), 12);
    assert!(!engine.add_effect("does_not_exist"));
    assert!(!engine.remove_effect("does_not_exist"));
    assert!(!engine.move_effect("does_not_exist", 1));
}

#[test]
fn engine_can_add_and_remove_registry_effects() {
    let mut engine = AudioEngine::new();
    assert!(engine.remove_effect("gain"));
    assert!(engine.add_effect("gain"));
    assert!(engine.move_effect("gain", 1));
    assert!(engine.remove_effect("gain"));
}

#[test]
fn engine_rejects_duplicate_effect_names() {
    let mut engine = AudioEngine::new();
    let before = engine.effect_names().len();
    assert!(!engine.add_effect("gain"));
    assert!(!engine.add_effect("limiter"));
    assert_eq!(engine.effect_names().len(), before);

    assert!(engine.remove_effect("delay"));
    assert!(engine.add_effect("delay"));
    assert!(!engine.add_effect("delay"));
    assert_eq!(engine.effect_names().len(), before);
}
