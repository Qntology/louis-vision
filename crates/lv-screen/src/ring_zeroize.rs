//! Rolling privacy frame ring for the upper vision plane (`lv-screen`).
//!
//! The upper vision plane keeps the last `window_ms` of frame snapshots. When the privacy
//! epoch changes, or the lockdown asks, every held byte is set to `0x00` before release.
//! Frames that leave the window (eviction or a late arrival) are zeroed before they are
//! dropped as well, so no freed heap keeps snapshot bytes.
//!
//! Every call is synchronous, takes no lock and starts no thread. A wipe runs on the caller's
//! thread in time linear in the held bytes, so call it off the reflex and physical control
//! threads.

use std::collections::VecDeque;

use zeroize::Zeroize;

/// Rolling window kept by the ring: the last 5 s of frame snapshots.
pub const PRIVACY_RING_WINDOW_MS: u64 = 5_000;

/// Time-windowed frame snapshot ring that zeroes every byte it releases.
///
/// Frames leave the window only when a newer frame is pushed. With no new pushes, held frames
/// stay until a wipe or a drop; expiry without new frames is not decided here.
///
/// It has no `Clone` and no serde on purpose, so frame bytes cannot escape the wipe through a
/// copy or a serialized form. Consumers read frames in place through [`Self::frames`].
pub struct RollingPrivacyFrameRing {
    window_ms: u64,
    newest_ts_ms: Option<u64>,
    last_epoch: u64,
    frames: VecDeque<(u64, Vec<u8>)>,
    wiped_bytes: u64,
}

/// Zeroes the elements and the spare capacity of `frame`, keeping its length.
/// The caller drops the frame afterwards. Returns the number of element bytes zeroed.
fn zero_frame(frame: &mut Vec<u8>) -> usize {
    let n = frame.len();
    frame.as_mut_slice().zeroize();
    frame.spare_capacity_mut().zeroize();
    n
}

impl RollingPrivacyFrameRing {
    pub fn new(window_ms: u64) -> Self {
        Self {
            window_ms,
            newest_ts_ms: None,
            last_epoch: 0,
            frames: VecDeque::new(),
            wiped_bytes: 0,
        }
    }

    /// Pushes one frame snapshot taken at `ts_ms`.
    ///
    /// A frame exactly `window_ms` older than the newest one is kept. Older frames, and a late
    /// frame that is already outside the window, are zeroed and dropped.
    pub fn push_frame(&mut self, ts_ms: u64, mut frame: Vec<u8>) {
        let newest = self.newest_ts_ms.map_or(ts_ms, |n| n.max(ts_ms));
        self.newest_ts_ms = Some(newest);
        let cutoff = newest.saturating_sub(self.window_ms);
        if ts_ms < cutoff {
            self.wiped_bytes += zero_frame(&mut frame) as u64;
            drop(frame);
            return;
        }
        self.frames.push_back((ts_ms, frame));
        while self.frames.front().is_some_and(|(ts, _)| *ts < cutoff) {
            if let Some((_, mut old)) = self.frames.pop_front() {
                self.wiped_bytes += zero_frame(&mut old) as u64;
                drop(old);
            }
        }
    }

    /// Zeroes every held frame without removing it. Returns the number of bytes zeroed.
    fn zero_frames_in_place(&mut self) -> usize {
        let mut total = 0usize;
        for (_, frame) in self.frames.iter_mut() {
            let n = zero_frame(frame);
            self.wiped_bytes += n as u64;
            total += n;
        }
        total
    }

    /// Zeroes every held frame, then releases them all. Returns the number of bytes zeroed.
    pub fn zeroize_all_on_epoch(&mut self) -> usize {
        let n = self.zero_frames_in_place();
        self.frames.clear();
        self.newest_ts_ms = None;
        n
    }

    /// Wipes the whole ring when `current_epoch` differs from the last privacy epoch seen,
    /// then stores it. Returns the number of bytes zeroed (0 when the epoch is unchanged).
    pub fn observe_privacy_epoch(&mut self, current_epoch: u64) -> usize {
        if current_epoch != self.last_epoch {
            self.last_epoch = current_epoch;
            self.zeroize_all_on_epoch()
        } else {
            0
        }
    }

    pub fn window_ms(&self) -> u64 {
        self.window_ms
    }

    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// Borrows the held frames, oldest first, so a consumer reads them in place instead of
    /// keeping its own copy outside the wipe.
    pub fn frames(&self) -> impl Iterator<Item = (u64, &[u8])> + '_ {
        self.frames.iter().map(|(ts, f)| (*ts, f.as_slice()))
    }

    /// Sum of the lengths of the frames still held.
    pub fn held_bytes(&self) -> usize {
        self.frames.iter().map(|(_, f)| f.len()).sum()
    }

    /// Total bytes zeroed so far (eviction, late frames and wipes).
    pub fn wiped_bytes(&self) -> u64 {
        self.wiped_bytes
    }
}

impl Zeroize for RollingPrivacyFrameRing {
    fn zeroize(&mut self) {
        self.zeroize_all_on_epoch();
    }
}

impl zeroize::ZeroizeOnDrop for RollingPrivacyFrameRing {}

impl Drop for RollingPrivacyFrameRing {
    fn drop(&mut self) {
        self.zeroize_all_on_epoch();
    }
}

impl std::fmt::Debug for RollingPrivacyFrameRing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RollingPrivacyFrameRing")
            .field("window_ms", &self.window_ms)
            .field("len", &self.len())
            .field("held_bytes", &self.held_bytes())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_privacy_ring_keeps_five_seconds_and_wipes_every_frame_on_lockdown() {
        let mut ring = RollingPrivacyFrameRing::new(PRIVACY_RING_WINDOW_MS);
        for i in 0..8u64 {
            let fill = 0x11u8 * (i as u8 + 1);
            ring.push_frame(i * 1000, vec![fill; 100 + i as usize]);
        }
        assert_eq!(ring.len(), 6);
        assert_eq!(ring.frames.front().unwrap().0, 2000);
        assert_eq!(ring.held_bytes(), (2..8).map(|i| 100 + i).sum::<usize>());
        assert_eq!(ring.held_bytes(), 627);
        assert_eq!(ring.wiped_bytes(), 100 + 101);
        let lent: Vec<(u64, usize, u8)> = ring.frames().map(|(ts, f)| (ts, f.len(), f[0])).collect();
        let want: Vec<(u64, usize, u8)> = (2..8u64).map(|i| (i * 1000, 100 + i as usize, 0x11 * (i as u8 + 1))).collect();
        assert_eq!(lent, want, "frames are lent in place, oldest first");

        ring.push_frame(1500, vec![0x77; 50]);
        assert_eq!(ring.len(), 6);
        assert_eq!(ring.wiped_bytes(), 251);

        let n = ring.zeroize_all_on_epoch();
        assert_eq!(n, 627);
        assert!(ring.is_empty());
        assert_eq!(ring.held_bytes(), 0);
        assert_eq!(ring.wiped_bytes(), 878);
    }

    #[test]
    fn zeroing_a_frame_clears_its_bytes_and_spare_capacity_before_release() {
        let mut v: Vec<u8> = Vec::with_capacity(64);
        v.extend_from_slice(&[0xAB; 48]);
        v.truncate(16);
        assert_eq!(zero_frame(&mut v), 16);
        assert_eq!(v.len(), 16);
        assert!(v.iter().all(|&b| b == 0));
        assert!(!v.spare_capacity_mut().is_empty());
        for slot in v.spare_capacity_mut().iter() {
            // zeroize wrote every spare slot, so each one is initialised.
            assert_eq!(unsafe { slot.assume_init_read() }, 0);
        }

        let mut ring = RollingPrivacyFrameRing::new(PRIVACY_RING_WINDOW_MS);
        for ts in [0u64, 10, 20] {
            ring.push_frame(ts, vec![0xAB; 32]);
        }
        assert_eq!(ring.zero_frames_in_place(), 96);
        assert_eq!(ring.len(), 3);
        assert!(ring.frames.iter().all(|(_, f)| f.len() == 32 && f.iter().all(|&b| b == 0)));
    }

    #[test]
    fn a_new_privacy_epoch_wipes_the_ring_and_the_same_epoch_keeps_it() {
        let mut ring = RollingPrivacyFrameRing::new(PRIVACY_RING_WINDOW_MS);
        for ts in [0u64, 10, 20] {
            ring.push_frame(ts, vec![0xAB; 32]);
        }
        assert_eq!(ring.observe_privacy_epoch(0), 0);
        assert_eq!(ring.len(), 3);
        assert_eq!(ring.observe_privacy_epoch(1), 96);
        assert!(ring.is_empty());

        ring.push_frame(30, vec![0xAB; 32]);
        assert_eq!(ring.observe_privacy_epoch(1), 0);
        assert_eq!(ring.len(), 1);

        let dbg = format!("{ring:?}");
        assert!(dbg.contains("len: 1"), "{dbg}");
        assert!(!dbg.contains("171"), "{dbg}");
        assert!(!dbg.to_ascii_lowercase().contains("0xab"), "{dbg}");
    }
}
