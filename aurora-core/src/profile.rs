//! Intelligent profiles for Rust, Discord, Streaming, Recording and
//! Music Performance — presets that configure DSP + device settings.

use crate::engine::{DspSettings, EngineConfig};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Profile {
    RustOutpost,
    Discord,
    Streaming,
    Recording,
    MusicPerformance,
    Default,
}

pub const ALL_PROFILES: [Profile; 6] = [
    Profile::RustOutpost,
    Profile::Discord,
    Profile::Streaming,
    Profile::Recording,
    Profile::MusicPerformance,
    Profile::Default,
];

impl Profile {
    pub fn name(&self) -> &'static str {
        match self {
            Profile::RustOutpost => "Rust Outpost",
            Profile::Discord => "Discord",
            Profile::Streaming => "Streaming",
            Profile::Recording => "Recording",
            Profile::MusicPerformance => "Music Performance",
            Profile::Default => "Balanced",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            Profile::RustOutpost => "In-game concert mode: music at 85%, voice 100%, bass +3dB, limiter on, ultra-low latency",
            Profile::Discord => "Voice priority, noise removal, echo cancellation, ducking on",
            Profile::Streaming => "Broadcast quality, light compression, consistent levels",
            Profile::Recording => "Transparent path, gentle makeup, wide dynamic range",
            Profile::MusicPerformance => "DJ suite: BPM sync, FX enabled, monitor on",
            Profile::Default => "Neutral starting point for any use",
        }
    }

    /// Apply the profile to DSP settings.
    pub fn apply(&self, dsp: &mut DspSettings) {
        *dsp = DspSettings::default();
        match self {
            Profile::RustOutpost => {
                dsp.track_a_gain_db = 0.0;
                dsp.track_a_eq[0] = 3.0; // bass boost
                dsp.master_gain_db = -1.0;
                dsp.limiter_enabled = true;
                dsp.limiter_ceiling_db = -0.5;
                dsp.compressor_enabled = true;
                dsp.compressor_threshold_db = -20.0;
                dsp.ducking_enabled = true;
                dsp.ducking_db = -14.0;
            }
            Profile::Discord => {
                dsp.ducking_enabled = true;
                dsp.ducking_db = -18.0;
                dsp.gate_enabled = true;
                dsp.gate_threshold_db = -40.0;
                dsp.compressor_enabled = true;
                dsp.compressor_threshold_db = -26.0;
                dsp.limiter_enabled = true;
                dsp.mic_gain_db = 4.0;
            }
            Profile::Streaming => {
                dsp.compressor_enabled = true;
                dsp.compressor_threshold_db = -28.0;
                dsp.limiter_enabled = true;
                dsp.limiter_ceiling_db = -1.5;
                dsp.auto_gain_enabled = true;
                dsp.ducking_enabled = true;
                dsp.ducking_db = -10.0;
            }
            Profile::Recording => {
                dsp.compressor_enabled = false;
                dsp.limiter_enabled = true;
                dsp.limiter_ceiling_db = -0.1;
                dsp.auto_gain_enabled = false;
            }
            Profile::MusicPerformance => {
                dsp.delay_enabled = false;
                dsp.reverb_enabled = false;
                dsp.limiter_enabled = true;
                dsp.limiter_ceiling_db = -0.3;
                dsp.compressor_enabled = true;
                dsp.compressor_threshold_db = -22.0;
            }
            Profile::Default => {}
        }
    }

    /// Recommended latency config per profile (buffer frames @48k).
    pub fn recommended_buffer(&self) -> u32 {
        match self {
            Profile::RustOutpost => 64,
            Profile::Discord => 128,
            Profile::Streaming => 192,
            Profile::Recording => 256,
            Profile::MusicPerformance => 96,
            Profile::Default => 128,
        }
    }
}

/// Returns recommended engine config for a profile.
pub fn recommend_engine(profile: Profile, sample_rate: u32) -> EngineConfig {
    let mut cfg = EngineConfig {
        sample_rate,
        buffer_frames: profile.recommended_buffer(),
        ..EngineConfig::default()
    };
    match profile {
        Profile::RustOutpost | Profile::MusicPerformance => {
            cfg.exclusive = true;
            cfg.capture_buffer_hns = 30_000;
        }
        _ => {
            cfg.exclusive = false;
            cfg.capture_buffer_hns = 50_000;
        }
    }
    cfg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_profiles_have_names_and_descriptions() {
        for p in ALL_PROFILES {
            assert!(!p.name().is_empty());
            assert!(!p.description().is_empty());
        }
    }

    #[test]
    fn apply_starts_from_defaults() {
        let mut dsp = DspSettings {
            track_a_gain_db: 12.0,
            ..DspSettings::default()
        };
        Profile::Default.apply(&mut dsp);
        assert_eq!(dsp.track_a_gain_db, 0.0);
    }

    #[test]
    fn rust_outpost_profile_is_low_latency_with_ducking() {
        let mut dsp = DspSettings::default();
        Profile::RustOutpost.apply(&mut dsp);
        assert_eq!(dsp.track_a_eq[0], 3.0, "bass boost expected");
        assert!(dsp.limiter_enabled);
        assert!(dsp.ducking_enabled);
        assert_eq!(Profile::RustOutpost.recommended_buffer(), 64);

        let cfg = recommend_engine(Profile::RustOutpost, 48000);
        assert!(cfg.exclusive);
        assert_eq!(cfg.buffer_frames, 64);
        assert_eq!(cfg.sample_rate, 48000);
    }

    #[test]
    fn discord_profile_enables_voice_chain() {
        let mut dsp = DspSettings::default();
        Profile::Discord.apply(&mut dsp);
        assert!(dsp.ducking_enabled);
        assert!(dsp.gate_enabled);
        assert_eq!(dsp.mic_gain_db, 4.0);

        let cfg = recommend_engine(Profile::Discord, 48000);
        assert!(!cfg.exclusive, "discord should use shared mode");
        assert_eq!(cfg.buffer_frames, 128);
    }

    #[test]
    fn recommend_engine_respects_sample_rate() {
        for p in ALL_PROFILES {
            let cfg = recommend_engine(p, 96000);
            assert_eq!(cfg.sample_rate, 96000);
            assert_eq!(cfg.buffer_frames, p.recommended_buffer());
        }
    }
}
