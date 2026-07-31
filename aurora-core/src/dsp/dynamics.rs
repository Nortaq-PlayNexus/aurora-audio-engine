//! Dynamics processors: compressor, limiter, noise gate — 64-bit float.

/// Feed-forward compressor with soft knee, attack/release envelope.
#[derive(Clone)]
pub struct Compressor {
    pub threshold_db: f64,
    pub ratio: f64,
    pub knee_db: f64,
    pub attack_s: f64,
    pub release_s: f64,
    pub makeup_db: f64,
    pub enabled: bool,
    envelope: f64,
    sample_rate: f64,
    /// Current gain reduction in dB (for metering).
    pub gain_reduction_db: f64,
}

impl Compressor {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            threshold_db: -24.0,
            ratio: 3.0,
            knee_db: 6.0,
            attack_s: 0.002,
            release_s: 0.08,
            makeup_db: 0.0,
            enabled: true,
            envelope: 0.0,
            sample_rate,
            gain_reduction_db: 0.0,
        }
    }

    #[inline]
    fn coeffs(&self) -> (f64, f64) {
        let at = (self.sample_rate * self.attack_s).max(1.0);
        let rt = (self.sample_rate * self.release_s).max(1.0);
        (1.0 / at, 1.0 / rt)
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        if !self.enabled {
            return x;
        }
        let (a_attack, a_release) = self.coeffs();
        let absx = x.abs();
        let target = if absx > self.envelope {
            absx
        } else {
            self.envelope * (1.0 - a_release) + absx * a_release
        };
        self.envelope += (target - self.envelope) * a_attack;

        let env_db = 20.0 * self.envelope.log10().max(-120.0);
        let knee_low = self.threshold_db - self.knee_db / 2.0;
        let knee_high = self.threshold_db + self.knee_db / 2.0;
        let over = if env_db > knee_high {
            env_db - self.threshold_db
        } else if env_db > knee_low {
            let t = (env_db - knee_low) / self.knee_db;
            t * t * self.knee_db / 2.0
        } else {
            0.0
        };
        let gain_db = -over * (1.0 - 1.0 / self.ratio) + self.makeup_db;
        self.gain_reduction_db = -over.max(0.0);
        10f64.powf(gain_db / 20.0) * x
    }
}

/// Brickwall peak limiter with lookahead-free, release-smoothing gain computer.
#[derive(Clone)]
pub struct Limiter {
    pub ceiling_db: f64,
    pub release_s: f64,
    pub enabled: bool,
    gain: f64,
    sample_rate: f64,
}

impl Limiter {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            ceiling_db: -1.0,
            release_s: 0.05,
            enabled: true,
            gain: 1.0,
            sample_rate,
        }
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        if !self.enabled {
            return x;
        }
        let ceiling = 10f64.powf(self.ceiling_db / 20.0);
        let absx = x.abs();
        if absx > ceiling {
            let need = ceiling / absx;
            if need < self.gain {
                self.gain = need;
            }
        } else {
            let rc = (self.sample_rate * self.release_s).max(1.0);
            self.gain += (1.0 - self.gain) * (1.0 / rc);
        }
        self.gain * x
    }

    pub fn reset(&mut self) {
        self.gain = 1.0;
    }
}

/// Noise gate: closes below threshold with attack/release.
#[derive(Clone)]
pub struct NoiseGate {
    pub threshold_db: f64,
    pub attack_s: f64,
    pub release_s: f64,
    pub floor_db: f64,
    pub enabled: bool,
    state: f64,
    sample_rate: f64,
    /// 0..1 open fraction (for metering).
    pub open: f64,
}

impl NoiseGate {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            threshold_db: -45.0,
            attack_s: 0.005,
            release_s: 0.12,
            floor_db: -80.0,
            enabled: false,
            state: 0.0,
            sample_rate,
            open: 1.0,
        }
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        if !self.enabled {
            self.open = 1.0;
            return x;
        }
        let db = 20.0 * x.abs().log10().max(-120.0);
        let target = if db > self.threshold_db { 1.0 } else { 0.0 };
        let a_attack = (self.sample_rate * self.attack_s).max(1.0);
        let a_release = (self.sample_rate * self.release_s).max(1.0);
        if target > self.state {
            self.state += (target - self.state) * (1.0 / a_attack);
        } else {
            self.state += (target - self.state) * (1.0 / a_release);
        }
        self.open = self.state;
        let gain = 10f64.powf(self.floor_db / 20.0);
        self.state * x + (1.0 - self.state) * gain * x
    }
}

/// Simple automatic gain control: slowly converges RMS to a target level.
#[derive(Clone)]
pub struct AutoGain {
    pub target_db: f64,
    pub speed: f64,
    pub enabled: bool,
    pub amount_db: f64,
    rms: f64,
}

impl AutoGain {
    pub fn new() -> Self {
        Self {
            target_db: -18.0,
            speed: 0.002,
            enabled: false,
            amount_db: 0.0,
            rms: 0.001,
        }
    }
    pub fn process(&mut self, l: &mut f64, r: &mut f64) {
        if !self.enabled {
            return;
        }
        self.rms += (((*l * *l + *r * *r) / 2.0).sqrt() - self.rms) * 0.01;
        if self.rms > 1e-6 {
            let cur_db = 20.0 * self.rms.log10();
            let err = self.target_db - cur_db;
            self.amount_db += err.clamp(-1.0, 1.0) * self.speed;
            self.amount_db = self.amount_db.clamp(-20.0, 20.0);
            let g = 10f64.powf(self.amount_db / 20.0);
            *l *= g;
            *r *= g;
        }
    }
}

impl Default for AutoGain {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limiter_clamps_peak() {
        let mut lim = Limiter::new(48000.0);
        lim.release_s = 0.0001;
        let mut peak = 0.0f64;
        for _ in 0..1000 {
            let v = lim.process(2.0);
            peak = peak.max(v);
        }
        let ceiling = 10f64.powf(lim.ceiling_db / 20.0);
        assert!(
            peak <= ceiling + 0.05,
            "peak {} > ceiling {}",
            peak,
            ceiling
        );
    }

    #[test]
    fn limiter_disabled_is_transparent() {
        let mut lim = Limiter::new(48000.0);
        lim.enabled = false;
        assert_eq!(lim.process(2.0), 2.0);
    }

    #[test]
    fn limiter_recovers_after_transient() {
        let mut lim = Limiter::new(48000.0);
        lim.release_s = 0.01;
        // Push it into limiting.
        for _ in 0..200 {
            let _ = lim.process(2.0);
        }
        // Quiet signal should let gain recover toward unity.
        let mut recovered = 0.0f64;
        for _ in 0..10000 {
            recovered = lim.process(0.01);
        }
        assert!(
            (recovered - 0.01).abs() < 0.005,
            "limiter did not recover: {}",
            recovered
        );
    }

    #[test]
    fn compressor_reduces_gain_above_threshold() {
        let mut comp = Compressor::new(48000.0);
        comp.threshold_db = -20.0;
        comp.ratio = 4.0;
        comp.attack_s = 0.0005;
        comp.release_s = 0.005;

        // High-level input (0.5 ~ -6 dB, well above threshold).
        let input = 0.5f64;
        let mut out = 0.0f64;
        for _ in 0..4800 {
            out = comp.process(input);
        }
        assert!(
            out < input - 0.05,
            "compressor should reduce a sustained hot signal: out {} in {}",
            out,
            input
        );
        assert!(
            comp.gain_reduction_db < -1.0,
            "gain reduction meter should engage"
        );
    }

    #[test]
    fn compressor_below_threshold_is_mostly_transparent() {
        let mut comp = Compressor::new(48000.0);
        comp.threshold_db = -40.0;
        comp.ratio = 10.0;
        comp.attack_s = 0.0005;
        let input = 0.001f64; // -60 dB, well below threshold
        let mut out = 0.0f64;
        for _ in 0..4800 {
            out = comp.process(input);
        }
        assert!(
            (out - input).abs() < input * 0.1,
            "quiet signal should be untouched: out {} in {}",
            out,
            input
        );
    }

    #[test]
    fn gate_closes_below_threshold() {
        let mut gate = NoiseGate::new(48000.0);
        gate.enabled = true;
        gate.threshold_db = -40.0;
        gate.release_s = 0.005;

        // Silence (floor) should be gated toward the floor gain.
        let floor_gain = 10f64.powf(gate.floor_db / 20.0);
        let mut out = 1.0f64;
        for _ in 0..10000 {
            out = gate.process(0.0);
        }
        assert!(out < 1e-6, "gate should attenuate silence: {}", out);
        assert!(gate.open < 0.01, "gate should be closed");
        let _ = floor_gain;

        // A loud signal opens the gate.
        for _ in 0..4800 {
            out = gate.process(0.9);
        }
        assert!(
            (out - 0.9).abs() < 0.05,
            "gate should pass loud signal: {}",
            out
        );
        assert!(gate.open > 0.9, "gate should be open");
    }

    #[test]
    fn autogain_boosts_quiet_input() {
        let mut ag = AutoGain::new();
        ag.enabled = true;
        ag.target_db = -18.0;
        ag.speed = 0.01;

        // Quiet input (-60 dB) should drive gain up toward the cap.
        let mut l = 0.001f64;
        let mut r = 0.001f64;
        for _ in 0..10000 {
            ag.process(&mut l, &mut r);
        }
        assert!(
            ag.amount_db > 0.0,
            "auto gain should boost a quiet signal, got {}",
            ag.amount_db
        );
        assert!(ag.amount_db <= 20.0, "auto gain must stay within its cap");
    }

    #[test]
    fn autogain_is_disabled_by_default_behavior() {
        let mut ag = AutoGain::new();
        ag.enabled = false;
        let mut l = 0.5f64;
        let mut r = 0.5f64;
        for _ in 0..100 {
            ag.process(&mut l, &mut r);
        }
        assert_eq!(ag.amount_db, 0.0);
    }
}
