//! Biquad IIR filters (RBJ audio EQ cookbook) implemented in 64-bit float.

pub enum FilterKind {
    LowPass,
    HighPass,
    Peaking,
    LowShelf,
    HighShelf,
}

#[derive(Clone)]
pub struct Biquad {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
    z1: f64,
    z2: f64,
}

impl Biquad {
    pub fn bypass() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    pub fn design(kind: FilterKind, sample_rate: f64, freq: f64, q: f64, gain_db: f64) -> Self {
        let a = 10f64.powf(gain_db / 40.0);
        let w0 = 2.0 * std::f64::consts::PI * (freq / sample_rate).clamp(0.0001, 0.49);
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q);

        let (b0, b1, b2, a0, a1, a2) = match kind {
            FilterKind::LowPass => (
                (1.0 - cos_w0) / 2.0,
                1.0 - cos_w0,
                (1.0 - cos_w0) / 2.0,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            FilterKind::HighPass => (
                (1.0 + cos_w0) / 2.0,
                -(1.0 + cos_w0),
                (1.0 + cos_w0) / 2.0,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            FilterKind::Peaking => (
                1.0 + alpha * a,
                -2.0 * cos_w0,
                1.0 - alpha * a,
                1.0 + alpha / a,
                -2.0 * cos_w0,
                1.0 - alpha / a,
            ),
            FilterKind::LowShelf => {
                let s = 1.0;
                let sn = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) - (a - 1.0) * cos_w0 + sn * s),
                    2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0),
                    a * ((a + 1.0) - (a - 1.0) * cos_w0 - sn * s),
                    (a + 1.0) + (a - 1.0) * cos_w0 + sn * s,
                    -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0),
                    (a + 1.0) + (a - 1.0) * cos_w0 - sn * s,
                )
            }
            FilterKind::HighShelf => {
                let s = 1.0;
                let sn = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) + (a - 1.0) * cos_w0 + sn * s),
                    -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0),
                    a * ((a + 1.0) + (a - 1.0) * cos_w0 - sn * s),
                    (a + 1.0) - (a - 1.0) * cos_w0 + sn * s,
                    2.0 * ((a - 1.0) - (a + 1.0) * cos_w0),
                    (a + 1.0) - (a - 1.0) * cos_w0 - sn * s,
                )
            }
        };

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    pub fn set_coeffs(&mut self, b0: f64, b1: f64, b2: f64, a1: f64, a2: f64) {
        self.b0 = b0;
        self.b1 = b1;
        self.b2 = b2;
        self.a1 = a1;
        self.a2 = a2;
    }

    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

/// 3-band parametric EQ: low / mid / high (all peaking), operating on stereo.
#[derive(Clone)]
pub struct ThreeBandEq {
    pub low: Biquad,
    pub mid: Biquad,
    pub high: Biquad,
}

impl ThreeBandEq {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            low: Biquad::design(FilterKind::Peaking, sample_rate, 120.0, 0.9, 0.0),
            mid: Biquad::design(FilterKind::Peaking, sample_rate, 1000.0, 0.9, 0.0),
            high: Biquad::design(FilterKind::Peaking, sample_rate, 8000.0, 0.9, 0.0),
        }
    }

    pub fn set_band(&mut self, band: usize, gain_db: f64, sample_rate: f64) {
        let filter = match band {
            0 => &mut self.low,
            1 => &mut self.mid,
            _ => &mut self.high,
        };
        let freq = match band {
            0 => 120.0,
            1 => 1000.0,
            _ => 8000.0,
        };
        *filter = Biquad::design(FilterKind::Peaking, sample_rate, freq, 0.9, gain_db);
    }

    pub fn process_stereo(&mut self, l: &mut f64, r: &mut f64) {
        *l = self.low.process(*l);
        *l = self.mid.process(*l);
        *l = self.high.process(*l);
        *r = self.low.process(*r);
        *r = self.mid.process(*r);
        *r = self.high.process(*r);
    }

    pub fn reset(&mut self) {
        self.low.reset();
        self.mid.reset();
        self.high.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bypass_is_transparent() {
        let mut f = Biquad::bypass();
        assert!((f.process(0.5) - 0.5).abs() < 1e-12);
    }

    #[test]
    fn lowpass_attenuates_high_frequencies() {
        let sr = 48000.0;
        let cutoff = 1000.0;
        let mut lp = Biquad::design(FilterKind::LowPass, sr, cutoff, 0.707, 0.0);
        let mut hp = Biquad::design(FilterKind::HighPass, sr, cutoff, 0.707, 0.0);

        let low_gain = |f: f64, filter: &mut Biquad| {
            filter.reset();
            let mut peak = 0.0f64;
            for n in 0..48000 {
                let x = (2.0 * std::f64::consts::PI * f * n as f64 / sr).sin();
                peak = peak.max(filter.process(x).abs());
            }
            peak
        };

        // A 100 Hz sine is well below cutoff: lowpass passes ~unity, highpass rejects hard.
        assert!(low_gain(100.0, &mut lp) > 0.9, "lowpass rejected low freq");
        assert!(low_gain(100.0, &mut hp) < 0.1, "highpass passed low freq");

        // A 12 kHz sine is well above cutoff: lowpass rejects hard.
        assert!(low_gain(12000.0, &mut lp) < 0.1, "lowpass passed high freq");
    }

    #[test]
    fn peaking_boost_gain_approaches_designed_value() {
        let sr = 48000.0;
        let center = 1000.0;
        let boost = 12.0;
        let mut pk = Biquad::design(FilterKind::Peaking, sr, center, 0.5, boost);

        let mut max_out = 0.0f64;
        for n in 0..24000 {
            let x = (2.0 * std::f64::consts::PI * center * n as f64 / sr).sin();
            max_out = max_out.max(pk.process(x).abs());
        }
        let expected = 10f64.powf(boost / 20.0);
        let err = (max_out - expected).abs() / expected;
        assert!(
            err < 0.25,
            "peaking gain err too large: {} vs {}",
            max_out,
            expected
        );
    }

    #[test]
    fn shelf_filters_are_stable_and_bounded() {
        // Positive and negative gain shelves must not blow up on a sustained signal.
        let sr = 48000.0;
        for (kind, freq, gain) in [
            (FilterKind::LowShelf, 200.0, 12.0),
            (FilterKind::LowShelf, 200.0, -12.0),
            (FilterKind::HighShelf, 3000.0, 12.0),
            (FilterKind::HighShelf, 3000.0, -12.0),
        ] {
            let mut f = Biquad::design(kind, sr, freq, 0.707, gain);
            let mut max_out = 0.0f64;
            for n in 0..24000 {
                let x = (2.0 * std::f64::consts::PI * freq * n as f64 / sr).sin();
                max_out = max_out.max(f.process(x).abs());
            }
            assert!(
                max_out < 5.0,
                "shelf filter diverged ({} dB @ {} Hz): {}",
                gain,
                freq,
                max_out
            );
        }
    }

    #[test]
    fn three_band_eq_zero_gain_is_near_transparent() {
        let sr = 48000.0;
        let mut eq = ThreeBandEq::new(sr);
        let mut max_err = 0.0f64;
        // Feed a burst of mixed frequencies; at 0 dB per band output should track input.
        for n in 0..2000 {
            let x = (0.1 * n as f64).sin() + 0.5 * (0.7 * n as f64).sin();
            let mut l = x;
            let mut r = -x;
            eq.process_stereo(&mut l, &mut r);
            max_err = max_err.max((l + r).abs());
        }
        assert!(
            max_err < 1e-9,
            "stereo cancellation should be preserved at 0 dB"
        );
    }
}
