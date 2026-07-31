//! Effects: delay, reverb, crossfader, and simple AI-style ducking/voice enhancement.

/// Stereo feedback delay.
#[derive(Clone)]
pub struct Delay {
    buf: Vec<f64>,
    pos: usize,
    sample_rate: f64,
    pub enabled: bool,
    pub time_ms: f64,
    pub feedback: f64,
    pub mix: f64,
}

impl Delay {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            buf: vec![0.0; (sample_rate as usize * 2).next_power_of_two()],
            pos: 0,
            sample_rate,
            enabled: false,
            time_ms: 250.0,
            feedback: 0.35,
            mix: 0.3,
        }
    }

    #[inline]
    pub fn process(&mut self, l: &mut f64, r: &mut f64) {
        if !self.enabled {
            return;
        }
        let delay_frames = (self.time_ms * self.sample_rate / 1000.0) as usize;
        let mask = self.buf.len() - 1;
        let idx = (self.pos + self.buf.len() - delay_frames.min(self.buf.len() - 1)) & mask;
        let dl = self.buf[idx];
        let dr = self.buf[(idx + 1) & mask];

        let wl = *l;
        let wr = *r;
        self.buf[self.pos] = wl + dl * self.feedback;
        self.buf[(self.pos + 1) & mask] = wr + dr * self.feedback;
        self.pos = (self.pos + 2) & mask;

        *l = wl * (1.0 - self.mix) + dl * self.mix;
        *r = wr * (1.0 - self.mix) + dr * self.mix;
    }
}

/// Cheap Schroeder-style reverb (4 comb + 2 allpass), mono-compatible stereo.
#[derive(Clone)]
pub struct Reverb {
    #[allow(dead_code)]
    sample_rate: f64,
    comb_l: Vec<Comb>,
    comb_r: Vec<Comb>,
    allpass_l: Vec<Allpass>,
    allpass_r: Vec<Allpass>,
    pub enabled: bool,
    pub mix: f64,
    pub room_size: f64,
    pub damping: f64,
}

#[derive(Clone)]
struct Comb {
    buf: Vec<f64>,
    pos: usize,
    feedback: f64,
    damping: f64,
    filter: f64,
}

impl Comb {
    fn new(size: usize) -> Self {
        Self {
            buf: vec![0.0; size],
            pos: 0,
            feedback: 0.84,
            damping: 0.5,
            filter: 0.0,
        }
    }
    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        let buf_x = self.buf[self.pos];
        self.filter = buf_x * (1.0 - self.damping) + self.filter * self.damping;
        let out = buf_x;
        self.buf[self.pos] = x + self.filter * self.feedback;
        self.pos = (self.pos + 1) % self.buf.len();
        out
    }
}

#[derive(Clone)]
struct Allpass {
    buf: Vec<f64>,
    pos: usize,
    feedback: f64,
}

impl Allpass {
    fn new(size: usize) -> Self {
        Self {
            buf: vec![0.0; size],
            pos: 0,
            feedback: 0.5,
        }
    }
    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        let buf_x = self.buf[self.pos];
        let out = buf_x - x;
        self.buf[self.pos] = x + buf_x * self.feedback;
        self.pos = (self.pos + 1) % self.buf.len();
        out
    }
}

impl Reverb {
    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate.max(8000.0);
        let base = |ms: f64| (sr * ms / 1000.0) as usize;
        Self {
            sample_rate,
            comb_l: vec![
                Comb::new(base(29.7)),
                Comb::new(base(37.1)),
                Comb::new(base(41.1)),
                Comb::new(base(43.7)),
            ],
            comb_r: vec![
                Comb::new(base(30.5)),
                Comb::new(base(39.9)),
                Comb::new(base(40.7)),
                Comb::new(base(44.8)),
            ],
            allpass_l: vec![Allpass::new(base(5.0)), Allpass::new(base(1.7))],
            allpass_r: vec![Allpass::new(base(5.6)), Allpass::new(base(1.6))],
            enabled: false,
            mix: 0.25,
            room_size: 0.8,
            damping: 0.4,
        }
    }

    pub fn apply_settings(&mut self) {
        let fb = 0.55 + self.room_size * 0.4;
        for c in self.comb_l.iter_mut().chain(self.comb_r.iter_mut()) {
            c.feedback = fb;
            c.damping = self.damping;
        }
    }

    #[inline]
    pub fn process(&mut self, l: &mut f64, r: &mut f64) {
        if !self.enabled {
            return;
        }
        let dry_l = *l;
        let dry_r = *r;
        for c in self.comb_l.iter_mut() {
            *l = c.process(*l);
        }
        for c in self.comb_r.iter_mut() {
            *r = c.process(*r);
        }
        for a in self.allpass_l.iter_mut() {
            *l = a.process(*l);
        }
        for a in self.allpass_r.iter_mut() {
            *r = a.process(*r);
        }
        let wet = self.mix;
        *l = dry_l * (1.0 - wet) + *l * wet;
        *r = dry_r * (1.0 - wet) + *r * wet;
    }
}

/// Equal-power crossfader between track A and track B (0 = A, 1 = B).
pub struct Crossfader {
    pub position: f64,
    pub curve: f64, // 0=linear, 1=equal-power
}

impl Crossfader {
    pub fn new() -> Self {
        Self {
            position: 0.0,
            curve: 1.0,
        }
    }

    pub fn gains(&self) -> (f64, f64) {
        let p = self.position.clamp(0.0, 1.0);
        let c = self.curve.clamp(0.0, 1.0);
        let a = if c == 0.0 {
            1.0 - p
        } else {
            (p * std::f64::consts::FRAC_PI_2).cos()
        };
        let b = if c == 0.0 {
            p
        } else {
            (p * std::f64::consts::FRAC_PI_2).sin()
        };
        (a, b)
    }
}

impl Default for Crossfader {
    fn default() -> Self {
        Self::new()
    }
}

/// Ducking: lowers the background (music) channel when voice is detected.
#[derive(Clone)]
pub struct Duck {
    pub enabled: bool,
    pub duck_db: f64,
    pub attack_s: f64,
    pub release_s: f64,
    pub threshold_db: f64,
    gain: f64,
    sample_rate: f64,
}

impl Duck {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            enabled: false,
            duck_db: -12.0,
            attack_s: 0.01,
            release_s: 0.4,
            threshold_db: -30.0,
            gain: 1.0,
            sample_rate,
        }
    }

    /// `voice_lvl_db` is the current voice envelope level; returns music gain.
    pub fn process(&mut self, voice_lvl_db: f64) -> f64 {
        let target = if self.enabled && voice_lvl_db > self.threshold_db {
            10f64.powf(self.duck_db / 20.0)
        } else {
            1.0
        };
        let a = if target < self.gain {
            (self.sample_rate * self.attack_s).max(1.0)
        } else {
            (self.sample_rate * self.release_s).max(1.0)
        };
        self.gain += (target - self.gain) * (1.0 / a);
        self.gain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossfade_center_sums_ok() {
        let mut x = Crossfader::new();
        x.position = 0.5;
        let (a, b) = x.gains();
        assert!(a > 0.5 && b > 0.5 && (a * a + b * b - 1.0).abs() < 1e-6);
    }

    #[test]
    fn crossfade_endpoints_are_clean() {
        let mut x = Crossfader::new();
        x.position = 0.0;
        let (a, b) = x.gains();
        assert!((a - 1.0).abs() < 1e-9 && b.abs() < 1e-9);
        x.position = 1.0;
        let (a, b) = x.gains();
        assert!(a.abs() < 1e-9 && (b - 1.0).abs() < 1e-9);
    }

    #[test]
    fn crossfade_linear_curve_is_summing() {
        let mut x = Crossfader::new();
        x.curve = 0.0;
        for p in [0.0, 0.25, 0.5, 0.75, 1.0] {
            x.position = p;
            let (a, b) = x.gains();
            assert!((a + b - 1.0).abs() < 1e-9, "linear crossfade must sum to 1");
        }
    }

    #[test]
    fn delay_creates_tail() {
        let mut d = Delay::new(48000.0);
        d.enabled = true;
        let mut max = 0.0f64;
        for i in 0..48000 {
            let mut x = if i == 0 { 1.0 } else { 0.0 };
            let mut y = x;
            d.process(&mut x, &mut y);
            max = max.max(x).max(y);
        }
        assert!(max > 0.01);
    }

    #[test]
    fn delay_disabled_is_transparent() {
        let mut d = Delay::new(48000.0);
        d.enabled = false;
        let mut x = 0.3;
        let mut y = -0.3;
        d.process(&mut x, &mut y);
        assert_eq!(x, 0.3);
        assert_eq!(y, -0.3);
    }

    #[test]
    fn delay_echo_occurs_at_desired_time() {
        let sr = 48000.0;
        let mut d = Delay::new(sr);
        d.enabled = true;
        d.mix = 1.0;
        d.feedback = 0.0;
        d.time_ms = 100.0; // 4800 samples; stereo interleaved => 2400 frames

        // Impulse at frame 0 (left channel only).
        let mut peak_frame = None;
        for i in 0..20000 {
            let mut x = if i == 0 { 1.0 } else { 0.0 };
            let mut y = 0.0;
            d.process(&mut x, &mut y);
            if x.abs() > 0.5 && peak_frame.is_none() {
                peak_frame = Some(i);
            }
        }
        assert_eq!(
            peak_frame,
            Some(2400),
            "echo should arrive after exactly 2400 frames"
        );
    }

    #[test]
    fn reverb_produces_decaying_tail() {
        let mut r = Reverb::new(48000.0);
        r.enabled = true;
        r.apply_settings();
        let mut peak = 0.0f64;
        let mut tail_sum = 0.0f64;
        let mut late_sum = 0.0f64;
        for i in 0..96000 {
            let mut x = if i == 0 { 1.0 } else { 0.0 };
            let mut y = if i == 0 { 1.0 } else { 0.0 };
            r.process(&mut x, &mut y);
            peak = peak.max(x.abs()).max(y.abs());
            if i > 4800 {
                tail_sum += y.abs();
            }
            if i > 48000 {
                late_sum += y.abs();
            }
        }
        assert!(peak > 0.01, "reverb should ring on an impulse");
        assert!(tail_sum > late_sum, "reverb tail should decay over time");
    }

    #[test]
    fn reverb_disabled_is_transparent() {
        let mut r = Reverb::new(48000.0);
        r.enabled = false;
        let mut x = 0.4;
        let mut y = 0.4;
        r.process(&mut x, &mut y);
        assert_eq!(x, 0.4);
        assert_eq!(y, 0.4);
    }

    #[test]
    fn duck_reduces_gain_when_voice_present() {
        let mut d = Duck::new(48000.0);
        d.enabled = true;
        d.duck_db = -12.0;
        let mut min_gain = 1.0f64;
        for _ in 0..4800 {
            let g = d.process(-10.0); // loud voice, above -30 dB threshold
            min_gain = min_gain.min(g);
        }
        let ducked = 10f64.powf(-12.0 / 20.0);
        assert!(
            (min_gain - ducked).abs() < 0.05,
            "music should duck toward {} dB, got gain {}",
            -12.0,
            min_gain
        );
    }

    #[test]
    fn duck_recovers_when_voice_stops() {
        let mut d = Duck::new(48000.0);
        d.enabled = true;
        d.duck_db = -12.0;
        d.release_s = 0.01;
        for _ in 0..4800 {
            let _ = d.process(-10.0);
        }
        let mut g = 0.0f64;
        for _ in 0..4800 {
            g = d.process(-90.0); // silence
        }
        assert!(
            (g - 1.0).abs() < 0.05,
            "duck should recover to unity, got {}",
            g
        );
    }

    #[test]
    fn duck_disabled_stays_at_unity() {
        let mut d = Duck::new(48000.0);
        d.enabled = false;
        for _ in 0..4800 {
            let g = d.process(-10.0);
            assert_eq!(g, 1.0);
        }
    }
}
