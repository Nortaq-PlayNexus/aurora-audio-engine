//! SPSC (single-producer / single-consumer) lock-free ring buffer
//! for zero-copy interleaved stereo float sample exchange between
//! capture, DSP and render threads.
//!
//! Safety: `push` may only be called by the producer thread and `pop`
//! only by the consumer thread. The sample storage is guarded by
//! `UnsafeCell`; soundness relies on the SPSC contract (the same index
//! is never written/read concurrently).

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct Ring {
    buf: UnsafeCell<Vec<f32>>,
    mask: usize,
    write: AtomicUsize,
    read: AtomicUsize,
}

// SPSC: the buffer is only ever touched by one side at a time.
unsafe impl Send for Ring {}
unsafe impl Sync for Ring {}

impl Ring {
    /// `frames` is the capacity in stereo frames; must be a power of two.
    pub fn new(frames: usize) -> Self {
        assert!(
            frames.is_power_of_two(),
            "ring capacity must be power of two"
        );
        Self {
            buf: UnsafeCell::new(vec![0.0f32; frames * 2]),
            mask: frames * 2 - 1,
            write: AtomicUsize::new(0),
            read: AtomicUsize::new(0),
        }
    }

    pub fn capacity_frames(&self) -> usize {
        self.buf_len() / 2
    }

    fn buf_len(&self) -> usize {
        unsafe { (*self.buf.get()).len() }
    }

    pub fn len(&self) -> usize {
        let w = self.write.load(Ordering::Acquire);
        let r = self.read.load(Ordering::Acquire);
        w.wrapping_sub(r) / 2
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Producer side: push interleaved stereo frames. Returns frames written.
    pub fn push(&self, data: &[f32]) -> usize {
        let w = self.write.load(Ordering::Relaxed);
        let r = self.read.load(Ordering::Acquire);
        let occupied = w.wrapping_sub(r);
        let len = self.buf_len();
        let space = len - occupied;
        let n = space.min(data.len());
        let mask = self.mask;
        let buf = unsafe { &mut *self.buf.get() };
        for i in 0..n {
            buf[(w + i) & mask] = data[i];
        }
        self.write.store(w.wrapping_add(n), Ordering::Release);
        n / 2
    }

    /// Consumer side: pop up to `out.len()` interleaved stereo frames into `out`.
    /// Returns frames written.
    pub fn pop(&self, out: &mut [f32]) -> usize {
        let r = self.read.load(Ordering::Relaxed);
        let w = self.write.load(Ordering::Acquire);
        let n = w.wrapping_sub(r).min(out.len());
        let mask = self.mask;
        let buf = unsafe { &*self.buf.get() };
        for i in 0..n {
            out[i] = buf[(r + i) & mask];
        }
        self.read.store(r.wrapping_add(n), Ordering::Release);
        n / 2
    }

    /// Clear the buffer (safe when both sides are stopped).
    pub fn clear(&self) {
        let w = self.write.load(Ordering::Relaxed);
        self.read.store(w, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let ring = Ring::new(8);
        let mut src = vec![0.0f32; 16];
        for (i, v) in src.iter_mut().enumerate() {
            *v = i as f32;
        }
        assert_eq!(ring.push(&src), 8);
        assert_eq!(ring.len(), 8);
        let mut out = vec![0.0f32; 16];
        assert_eq!(ring.pop(&mut out), 8);
        assert_eq!(&out[..16], &src[..16]);
        assert_eq!(ring.len(), 0);
    }

    #[test]
    fn wraps() {
        let ring = Ring::new(4);
        let a = [1.0f32; 8];
        let b = [2.0f32; 8];
        let mut out = [0.0f32; 8];
        ring.push(&a);
        ring.pop(&mut out);
        ring.push(&b);
        ring.pop(&mut out);
        assert_eq!(out[0], 2.0);
    }

    #[test]
    fn push_never_overwrites_unread_data() {
        let ring = Ring::new(2); // capacity 2 frames = 4 samples
        let a = [1.0f32; 4];
        let b = [2.0f32; 4];
        let c = [3.0f32; 4];
        assert_eq!(ring.push(&a), 2);
        // Buffer is full; no space for b.
        assert_eq!(ring.push(&b), 0);
        // Drain.
        let mut out = [0.0f32; 4];
        assert_eq!(ring.pop(&mut out), 2);
        assert_eq!(&out, &a);
        // Now b fits.
        assert_eq!(ring.push(&b), 2);
        assert_eq!(ring.push(&c), 0);
    }

    #[test]
    fn pop_returns_available_frames() {
        let ring = Ring::new(4);
        let a = [1.0f32, 2.0, 3.0, 4.0]; // 2 frames
        ring.push(&a);
        let mut big = [0.0f32; 8];
        assert_eq!(ring.pop(&mut big), 2);
        assert_eq!(&big[..4], &a);
        assert!(ring.is_empty());
    }

    #[test]
    fn empty_pop_returns_zero() {
        let ring = Ring::new(4);
        let mut out = [0.0f32; 4];
        assert_eq!(ring.pop(&mut out), 0);
        assert!(ring.is_empty());
    }

    #[test]
    fn clear_resets_available_data() {
        let ring = Ring::new(4);
        ring.push(&[1.0f32; 4]);
        assert!(!ring.is_empty());
        ring.clear();
        assert!(ring.is_empty());
        let mut out = [0.0f32; 4];
        assert_eq!(ring.pop(&mut out), 0);
    }

    #[test]
    fn capacity_matches_requested_frames() {
        let ring = Ring::new(16);
        assert_eq!(ring.capacity_frames(), 16);
    }

    #[test]
    #[should_panic(expected = "power of two")]
    fn non_power_of_two_capacity_panics() {
        let _ = Ring::new(6);
    }
}
