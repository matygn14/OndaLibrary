//! Lock-free ring buffer for audio data transfer between decode and playback threads.
//!
//! Uses a single-producer, single-consumer (SPSC) design with atomic indices
//! for lock-free operation. Suitable for real-time audio constraints.

use std::cell::UnsafeCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Lock-free ring buffer for interleaved audio samples (f32).
///
/// Capacity must be a power of 2 for efficient modulo via bitmask.
/// Designed for SPSC (single producer, single consumer) access pattern.
pub struct AudioRingBuffer {
    /// Buffer storage (power of 2 capacity) - wrapped in UnsafeCell for interior mutability
    buffer: UnsafeCell<Box<[f32]>>,
    /// Buffer capacity in frames (not samples - divide by channels for sample count)
    capacity_frames: usize,
    /// Number of audio channels
    channels: usize,
    /// Producer write index (frames)
    write_index: AtomicUsize,
    /// Consumer read index (frames)
    read_index: AtomicUsize,
    /// Bitmask for fast modulo (capacity_frames - 1)
    mask: usize,
}

// SAFETY: AudioRingBuffer uses atomic indices for synchronization.
// The UnsafeCell only wraps the buffer data, which is accessed via atomic indices.
// Single-producer, single-consumer pattern ensures no data races on the buffer itself.
// The producer only writes to locations indicated by write_index, consumer only reads
// from locations indicated by read_index, and these never overlap due to the index protocol.
unsafe impl Send for AudioRingBuffer {}
unsafe impl Sync for AudioRingBuffer {}

impl AudioRingBuffer {
    /// Create a new ring buffer with the given capacity in frames.
    ///
    /// `capacity_frames` will be rounded up to the next power of 2.
    /// `channels` is the number of audio channels (e.g., 2 for stereo).
    pub fn new(capacity_frames: usize, channels: usize) -> Self {
        // Round up to next power of 2 for efficient modulo
        let capacity_frames = capacity_frames.next_power_of_two();
        let buffer_size = capacity_frames * channels;

        Self {
            buffer: UnsafeCell::new(vec![0.0; buffer_size].into_boxed_slice()),
            capacity_frames,
            channels,
            write_index: AtomicUsize::new(0),
            read_index: AtomicUsize::new(0),
            mask: capacity_frames - 1,
        }
    }

    /// Create a ring buffer with default capacity (8192 frames ≈ 170ms at 48kHz stereo).
    pub fn default(channels: usize) -> Self {
        const DEFAULT_CAPACITY_FRAMES: usize = 8192;
        Self::new(DEFAULT_CAPACITY_FRAMES, channels)
    }

    /// Get the buffer capacity in frames.
    pub fn capacity_frames(&self) -> usize {
        self.capacity_frames
    }

    /// Get the number of channels.
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Get the number of frames available for reading.
    pub fn available_read(&self) -> usize {
        let write = self.write_index.load(Ordering::Acquire);
        let read = self.read_index.load(Ordering::Acquire);
        (write.wrapping_sub(read)) & self.mask
    }

    /// Get the number of frames available for writing.
    pub fn available_write(&self) -> usize {
        self.capacity_frames - 1 - self.available_read()
    }

    /// Check if the buffer is empty.
    pub fn is_empty(&self) -> bool {
        self.available_read() == 0
    }

    /// Check if the buffer is full.
    pub fn is_full(&self) -> bool {
        self.available_write() == 0
    }

    /// Get the fill ratio (0.0 to 1.0).
    pub fn fill_ratio(&self) -> f32 {
        self.available_read() as f32 / (self.capacity_frames - 1) as f32
    }

    /// Get the number of frames available for writing.
    pub fn write_available(&self) -> usize {
        self.available_write()
    }

    /// Get the number of frames available for reading.
    pub fn read_available(&self) -> usize {
        self.available_read()
    }

    /// Reserve a mutable slice for writing.
    ///
    /// Returns a slice of `f32` with length up to available write capacity.
    /// The caller must call `commit` with the number of frames written.
    #[allow(clippy::mut_from_ref)]
    pub fn reserve(&self) -> &mut [f32] {
        let available = self.available_write();
        if available == 0 {
            return &mut [];
        }

        let write_idx = self.write_index.load(Ordering::Relaxed);
        let ch = self.channels;

        // SAFETY: Single-producer access - only this thread calls reserve
        let buffer = unsafe { &mut *self.buffer.get() };

        let first_segment = (self.capacity_frames - write_idx).min(available);
        let start = write_idx * ch;
        let end = start + first_segment * ch;

        &mut buffer[start..end]
    }

    /// Commit written frames.
    ///
    /// `frames` is the number of frames written (must be <= available_write()).
    pub fn commit(&self, frames: usize) {
        if frames == 0 {
            return;
        }

        let write_idx = self.write_index.load(Ordering::Relaxed);
        self.write_index
            .store((write_idx + frames) & self.mask, Ordering::Release);
    }

    /// Write interleaved audio frames to the buffer.
    ///
    /// Returns the number of frames actually written (may be less than input
    /// if buffer is full). Caller should handle partial writes.
    pub fn write_frames(&self, input: &[f32]) -> usize {
        if input.is_empty() {
            return 0;
        }

        let frames_in = input.len() / self.channels;
        if frames_in == 0 {
            return 0;
        }

        let available = self.available_write();
        let frames_to_write = frames_in.min(available);
        if frames_to_write == 0 {
            return 0;
        }

        let write_idx = self.write_index.load(Ordering::Relaxed);
        let ch = self.channels;

        // SAFETY: Single-producer access - only this thread calls write_frames
        let buffer = unsafe { &mut *self.buffer.get() };

        // Write in up to two segments (wrap around)
        let first_segment = (self.capacity_frames - write_idx).min(frames_to_write);

        // First segment
        let src_end = first_segment * ch;
        let dst_start = write_idx * ch;
        let dst_end = dst_start + src_end;
        buffer[dst_start..dst_end].copy_from_slice(&input[..src_end]);

        // Second segment (wrap around) if needed
        if first_segment < frames_to_write {
            let second_segment = frames_to_write - first_segment;
            let src_start = src_end;
            let src_end2 = src_start + second_segment * ch;
            buffer[0..second_segment * ch].copy_from_slice(&input[src_start..src_end2]);
        }

        // Update write index (release ordering ensures writes are visible to consumer)
        self.write_index
            .store((write_idx + frames_to_write) & self.mask, Ordering::Release);

        frames_to_write
    }

    /// Read interleaved audio frames from the buffer.
    ///
    /// Returns the number of frames actually read (may be less than requested
    /// if buffer is empty). Output slice must have at least `frames_requested * channels` capacity.
    pub fn read_frames(&self, output: &mut [f32], frames_requested: usize) -> usize {
        if frames_requested == 0 {
            return 0;
        }

        let available = self.available_read();
        let frames_to_read = frames_requested.min(available);
        if frames_to_read == 0 {
            return 0;
        }

        let read_idx = self.read_index.load(Ordering::Relaxed);
        let ch = self.channels;

        // SAFETY: Single-consumer access - only this thread calls read_frames
        let buffer = unsafe { &*self.buffer.get() };

        // Read in up to two segments (wrap around)
        let first_segment = (self.capacity_frames - read_idx).min(frames_to_read);

        // First segment
        let src_start = read_idx * ch;
        let src_end = src_start + first_segment * ch;
        let dst_end = first_segment * ch;
        output[..dst_end].copy_from_slice(&buffer[src_start..src_end]);

        // Second segment (wrap around) if needed
        if first_segment < frames_to_read {
            let second_segment = frames_to_read - first_segment;
            let src_start2 = 0;
            let src_end2 = second_segment * ch;
            let dst_start = first_segment * ch;
            let dst_end2 = dst_start + second_segment * ch;
            output[dst_start..dst_end2].copy_from_slice(&buffer[src_start2..src_end2]);
        }

        // Update read index (release ordering ensures consumer progress is visible)
        self.read_index
            .store((read_idx + frames_to_read) & self.mask, Ordering::Release);

        frames_to_read
    }

    /// Read frames and apply gain/EQ processing (for mixer integration).
    ///
    /// This combines reading with in-place gain application to avoid extra copies.
    pub fn read_frames_with_gain(
        &self,
        output: &mut [f32],
        frames_requested: usize,
        gain: f32,
    ) -> usize {
        let frames_read = self.read_frames(output, frames_requested);
        if gain != 1.0 && frames_read > 0 {
            for sample in &mut output[..frames_read * self.channels] {
                *sample *= gain;
            }
        }
        frames_read
    }

    /// Clear the buffer (reset indices).
    pub fn clear(&self) {
        self.write_index.store(0, Ordering::Relaxed);
        self.read_index.store(0, Ordering::Relaxed);
    }

    /// Get a reference to the underlying buffer for advanced usage.
    pub fn as_slice(&self) -> &[f32] {
        // SAFETY: Read-only access
        unsafe { &*self.buffer.get() }
    }
}

/// Thread-safe handle to a ring buffer for sharing between threads.
///
/// Since the ring buffer is lock-free SPSC, we can share it via Arc
/// when the producer and consumer are on different threads.
#[derive(Clone)]
pub struct RingBufferHandle {
    inner: Arc<AudioRingBuffer>,
}

impl RingBufferHandle {
    pub fn new(buffer: AudioRingBuffer) -> Self {
        Self {
            inner: Arc::new(buffer),
        }
    }

    pub fn capacity_frames(&self) -> usize {
        self.inner.capacity_frames()
    }

    pub fn channels(&self) -> usize {
        self.inner.channels()
    }

    pub fn available_read(&self) -> usize {
        self.inner.available_read()
    }

    pub fn available_write(&self) -> usize {
        self.inner.available_write()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn is_full(&self) -> bool {
        self.inner.is_full()
    }

    pub fn fill_ratio(&self) -> f32 {
        self.inner.fill_ratio()
    }

    pub fn write_frames(&self, input: &[f32]) -> usize {
        self.inner.write_frames(input)
    }

    pub fn read_frames(&self, output: &mut [f32], frames_requested: usize) -> usize {
        self.inner.read_frames(output, frames_requested)
    }

    pub fn read_frames_with_gain(
        &self,
        output: &mut [f32],
        frames_requested: usize,
        gain: f32,
    ) -> usize {
        self.inner
            .read_frames_with_gain(output, frames_requested, gain)
    }

    pub fn clear(&self) {
        self.inner.clear()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_basic_write_read() {
        let buffer = AudioRingBuffer::new(1024, 2); // stereo
        let handle = RingBufferHandle::new(buffer);

        // Write some frames
        let input = vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]; // 3 stereo frames
        let written = handle.write_frames(&input);
        assert_eq!(written, 3);

        // Read them back
        let mut output = vec![0.0; 6];
        let read = handle.read_frames(&mut output, 3);
        assert_eq!(read, 3);
        assert_eq!(output, input);
    }

    #[test]
    fn test_wrap_around() {
        let buffer = AudioRingBuffer::new(8, 1); // mono, small capacity
        let handle = RingBufferHandle::new(buffer);

        // Fill almost full
        let input = vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]; // 6 frames, capacity 8
        let written = handle.write_frames(&input);
        assert_eq!(written, 6);

        // Read 4 frames
        let mut output = vec![0.0; 4];
        let read = handle.read_frames(&mut output, 4);
        assert_eq!(read, 4);
        assert_eq!(output, vec![1.0, 2.0, 3.0, 4.0]);

        // Write more (should wrap)
        let input2 = vec![7.0, 8.0, 9.0, 10.0];
        let written2 = handle.write_frames(&input2);
        assert_eq!(written2, 4);

        // Read remaining
        let mut output2 = vec![0.0; 6];
        let read2 = handle.read_frames(&mut output2, 6);
        assert_eq!(read2, 6);
        assert_eq!(output2, vec![5.0, 6.0, 7.0, 8.0, 9.0, 10.0]);
    }

    #[test]
    fn test_full_empty() {
        let buffer = AudioRingBuffer::new(4, 1);
        let handle = RingBufferHandle::new(buffer);

        assert!(handle.is_empty());
        assert!(!handle.is_full());

        handle.write_frames(&[1.0, 2.0, 3.0]); // 3 frames, capacity 4 (3 usable)
        assert!(handle.is_full());
        assert!(!handle.is_empty());

        let mut out = vec![0.0; 3];
        handle.read_frames(&mut out, 3);
        assert!(handle.is_empty());
        assert!(!handle.is_full());
    }

    #[test]
    fn test_gain() {
        let buffer = AudioRingBuffer::new(1024, 2);
        let handle = RingBufferHandle::new(buffer);

        handle.write_frames(&[1.0, 2.0, 3.0, 4.0]); // 2 frames
        let mut output = vec![0.0; 4];
        handle.read_frames_with_gain(&mut output, 2, 0.5);
        assert_eq!(output, vec![0.5, 1.0, 1.5, 2.0]);
    }
}
