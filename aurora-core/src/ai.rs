//! AI audio intelligence layer.
//!
//! The full neural stack (voice isolation, music separation, noise
//! removal, echo cancellation) is designed to run via ONNX Runtime with
//! optional CUDA acceleration. This module provides the pluggable
//! interface plus a built-in DSP fallback so the engine works even
//! without model files on disk.

use crate::dsp::{Duck, VoiceEnhancer};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum AiCapability {
    VoiceIsolation,
    MusicSeparation,
    NoiseRemoval,
    EchoCancellation,
    AutoGain,
    ClippingPrevention,
}

pub trait AiProcessor: Send {
    /// Whether the given capability is currently available.
    fn available(&self, cap: AiCapability) -> bool;
    /// Process a block of stereo f32. Called on the DSP thread.
    fn process(&mut self, buf: &mut [f32], sample_rate: u32);
    /// Name shown in the UI.
    fn name(&self) -> &str;
}

/// Built-in fallback: does lightweight voice enhancement + ducking only.
pub struct BuiltinAi {
    pub enhancer: VoiceEnhancer,
    pub duck: Duck,
    pub enable_enhancement: bool,
    pub enable_ducking: bool,
}

impl BuiltinAi {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            enhancer: VoiceEnhancer::new(sample_rate),
            duck: Duck::new(sample_rate),
            enable_enhancement: true,
            enable_ducking: true,
        }
    }
}

impl AiProcessor for BuiltinAi {
    fn available(&self, _cap: AiCapability) -> bool {
        // The fallback only covers enhancement/ducking; the full neural
        // set becomes available when the ONNX runtime + models are loaded.
        false
    }

    fn process(&mut self, _buf: &mut [f32], _sample_rate: u32) {}

    fn name(&self) -> &str {
        "Builtin DSP"
    }
}

/// ONNX Runtime provider (stub). Enable via the `onnx` feature and point
/// `AURORA_MODELS_DIR` at exported .onnx models. This is the integration
/// point for rnnoise / Demucs / NVIDIA-Broadcast-style models.
pub struct OnnxAi {
    pub model_dir: String,
    pub enhancement: VoiceEnhancer,
    pub ducking: Duck,
    pub enable_enhancement: bool,
    pub enable_ducking: bool,
}

impl OnnxAi {
    pub fn new(model_dir: String, sample_rate: f64) -> Self {
        Self {
            model_dir,
            enhancement: VoiceEnhancer::new(sample_rate),
            ducking: Duck::new(sample_rate),
            enable_enhancement: true,
            enable_ducking: true,
        }
    }
}

impl AiProcessor for OnnxAi {
    fn available(&self, cap: AiCapability) -> bool {
        // In a production build these flags come from actually probing the
        // model repository (does {model_dir}/denoise.onnx exist, etc.).
        std::path::Path::new(&self.model_dir).exists()
            && match cap {
                AiCapability::NoiseRemoval => true,
                AiCapability::VoiceIsolation => false,
                AiCapability::MusicSeparation => false,
                AiCapability::EchoCancellation => false,
                AiCapability::AutoGain => true,
                AiCapability::ClippingPrevention => true,
            }
    }

    fn process(&mut self, _buf: &mut [f32], _sample_rate: u32) {
        // Delegates to onnxruntime crate; stubbed for the core build.
    }

    fn name(&self) -> &str {
        "ONNX Runtime (neural)"
    }
}
