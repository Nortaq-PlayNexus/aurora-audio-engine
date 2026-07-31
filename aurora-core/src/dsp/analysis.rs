//! Real-time FFT spectrum analysis using rustfft.

use rustfft::{num_complex::Complex32, FftPlanner};
use std::sync::Arc;

pub struct SpectrumAnalyzer {
    fft: Arc<dyn rustfft::Fft<f32>>,
    window: Vec<f32>,
    input: Vec<Complex32>,
    /// Log-spaced band magnitudes (dB, normalized to 0..1).
    bands: Vec<f32>,
    band_edges: Vec<usize>,
}

const FFT_SIZE: usize = 2048;
const NUM_BANDS: usize = 64;
const MIN_FREQ: f32 = 20.0;
const MAX_FREQ: f32 = 20000.0;

impl SpectrumAnalyzer {
    pub fn new() -> Self {
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(FFT_SIZE);
        let mut window = vec![0.0f32; FFT_SIZE];
        for (i, w) in window.iter_mut().enumerate() {
            let t = i as f32 / (FFT_SIZE - 1) as f32;
            *w = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * t).cos();
        }
        let mut edges = Vec::with_capacity(NUM_BANDS + 1);
        for b in 0..=NUM_BANDS {
            let f = MIN_FREQ * (MAX_FREQ / MIN_FREQ).powf(b as f32 / NUM_BANDS as f32);
            let bin = (f / 48000.0 * FFT_SIZE as f32) as usize;
            edges.push(bin.min(FFT_SIZE / 2));
        }
        Self {
            fft,
            window,
            input: vec![Complex32::default(); FFT_SIZE],
            bands: vec![0.0f32; NUM_BANDS],
            band_edges: edges,
        }
    }

    /// Feed a mono downmix of a stereo frame block; must be <= FFT_SIZE.
    pub fn process(&mut self, mono: &[f32]) {
        let n = mono.len().min(FFT_SIZE);
        for (i, c) in self.input.iter_mut().enumerate() {
            c.re = if i < n { mono[i] * self.window[i] } else { 0.0 };
            c.im = 0.0;
        }
        self.fft.process(&mut self.input);

        let mut peak_per_bin = vec![0.0f32; FFT_SIZE / 2];
        for (b, v) in peak_per_bin.iter_mut().enumerate() {
            *v = self.input[b].norm();
        }

        for (bi, edge) in self.band_edges.windows(2).enumerate() {
            let (lo, hi) = (edge[0], edge[1]);
            let mut sum = 0.0f32;
            let mut cnt = 0usize;
            for b in lo..hi {
                if b < peak_per_bin.len() {
                    sum += peak_per_bin[b];
                    cnt += 1;
                }
            }
            let avg = if cnt > 0 { sum / cnt as f32 } else { 0.0 };
            let db = 20.0 * avg.log10().max(-12.0);
            self.bands[bi] = ((db + 12.0) / 12.0).clamp(0.0, 1.0);
        }
    }

    pub fn bands(&self) -> &[f32] {
        &self.bands
    }

    pub fn bands_owned(&self) -> Vec<f32> {
        self.bands.clone()
    }
}

impl Default for SpectrumAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

/// Lightweight auto-correlation based BPM detector on a mono stream.
pub struct BpmDetector {
    buf: Vec<f32>,
    pos: usize,
    filled: usize,
    sample_rate: f32,
    pub bpm: f32,
}

impl BpmDetector {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            buf: vec![0.0; (sample_rate as usize * 4).next_power_of_two()],
            pos: 0,
            filled: 0,
            sample_rate,
            bpm: 0.0,
        }
    }

    pub fn push(&mut self, mono: &[f32]) {
        for &s in mono {
            self.buf[self.pos] = s;
            self.pos = (self.pos + 1) % self.buf.len();
            if self.filled < self.buf.len() {
                self.filled += 1;
            }
        }
    }

    pub fn detect(&mut self) -> f32 {
        if self.filled < self.buf.len() / 2 {
            return self.bpm;
        }
        // Compute energy envelope (abs + smoothing) for tempo robustness.
        let n = self.buf.len() / 2;
        let mut energy = vec![0.0f32; n];
        let mut prev = 0.0f32;
        for (i, e) in energy.iter_mut().enumerate() {
            let idx = (self.pos + i) % self.buf.len();
            let v = self.buf[idx].abs();
            prev = v * 0.2 + prev * 0.8;
            *e = prev;
        }
        // Autocorrelation over lag range 0.33s..1.0s (60-180 BPM).
        let min_lag = (0.33 * self.sample_rate) as usize;
        let max_lag = (1.0 * self.sample_rate) as usize;
        let mean = energy.iter().sum::<f32>() / n as f32;
        if mean <= 0.0 {
            return self.bpm;
        }
        let mut best_lag = 0usize;
        let mut best_score = 0.0f32;
        for lag in (min_lag..max_lag).step_by(4) {
            let mut sum = 0.0f32;
            let mut cnt = 0usize;
            let mut i = 0;
            while i + lag < n {
                sum += energy[i] * energy[i + lag];
                cnt += 1;
                i += 16;
            }
            let score = sum / cnt as f32;
            if score > best_score {
                best_score = score;
                best_lag = lag;
            }
        }
        if best_score > mean * mean * 0.5 {
            let bpm = 60.0 * self.sample_rate / best_lag as f32;
            if (60.0..=180.0).contains(&bpm) {
                self.bpm = if self.bpm > 0.0 {
                    self.bpm * 0.5 + bpm * 0.5
                } else {
                    bpm
                };
            }
        }
        self.bpm
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spectrum_has_expected_band_count() {
        let mut sa = SpectrumAnalyzer::new();
        let mut input = vec![0.0f32; 2048];
        for (i, v) in input.iter_mut().enumerate() {
            *v = (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / 48000.0).sin() * 0.5;
        }
        sa.process(&input);
        assert_eq!(sa.bands().len(), 64);
        // Every band must be normalized to 0..1.
        for &b in sa.bands() {
            assert!((0.0..=1.0).contains(&b), "band out of range: {}", b);
        }
    }

    #[test]
    fn spectrum_silence_is_flat_zero() {
        let mut sa = SpectrumAnalyzer::new();
        sa.process(&[0.0f32; 2048]);
        for &b in sa.bands() {
            assert!(b <= 0.001, "silence should produce near-zero bands");
        }
    }

    #[test]
    fn bpm_detector_finds_120_bpm() {
        let sr = 48000.0;
        let mut det = BpmDetector::new(sr);
        // A click train at 2 beats/second = 120 BPM.
        let beat_period = (sr / 2.0) as usize;
        let total = sr as usize * 4;
        let mut click = vec![0.0f32; 1024];
        click[0] = 1.0;
        let mut sent = 0usize;
        while sent < total {
            let mut block = vec![0.0f32; 1024];
            for (i, b) in block.iter_mut().enumerate() {
                let global = sent + i;
                if global.is_multiple_of(beat_period) {
                    *b = 1.0;
                }
            }
            det.push(&block);
            sent += 1024;
        }
        let bpm = det.detect();
        assert!((bpm - 120.0).abs() < 6.0, "expected ~120 BPM, got {}", bpm);
    }
}
