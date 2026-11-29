//! Multi-camera WebP snapshot ring buffer with strict byte-cap LRU eviction (`vision-sandbox v1.8`).

use std::collections::{HashMap, VecDeque};

use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CamFrameEntry {
    pub cam_id: String,
    pub frame_idx: u32,
    pub width: u32,
    pub height: u32,
    pub webp_bytes: Vec<u8>,
}

pub struct MultiCamRingBuffer {
    max_bytes: usize,
    used_bytes: usize,
    order: VecDeque<(String, u32)>,
    frames: HashMap<(String, u32), CamFrameEntry>,
    wiped_bytes: u64,
    last_epoch: u64,
}

impl MultiCamRingBuffer {
    pub fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes: max_bytes.max(4096),
            used_bytes: 0,
            order: VecDeque::new(),
            frames: HashMap::new(),
            wiped_bytes: 0,
            last_epoch: 0,
        }
    }

    pub fn push(&mut self, entry: CamFrameEntry) {
        let key = (entry.cam_id.clone(), entry.frame_idx);
        let sz = entry.webp_bytes.len();
        if let Some(mut old) = self.frames.remove(&key) {
            self.used_bytes = self.used_bytes.saturating_sub(old.webp_bytes.len());
            self.wiped_bytes += Self::zero_entry(&mut old) as u64;
            self.order.retain(|k| k != &key);
        }
        self.used_bytes += sz;
        self.frames.insert(key.clone(), entry);
        self.order.push_back(key);

        while self.used_bytes > self.max_bytes && self.order.len() > 1 {
            if let Some(evicted_key) = self.order.pop_front() {
                if let Some(mut old) = self.frames.remove(&evicted_key) {
                    self.used_bytes = self.used_bytes.saturating_sub(old.webp_bytes.len());
                    self.wiped_bytes += Self::zero_entry(&mut old) as u64;
                }
            }
        }
    }

    pub fn get(&self, cam_id: &str, frame_idx: u32) -> Option<&CamFrameEntry> {
        self.frames.get(&(cam_id.to_string(), frame_idx))
    }

    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    pub fn used_bytes(&self) -> usize {
        self.used_bytes
    }

    pub fn max_bytes(&self) -> usize {
        self.max_bytes
    }

    /// Zeroes the snapshot bytes and the spare capacity of `e`, keeping the length.
    /// The caller drops the entry afterwards. Returns the number of bytes zeroed.
    fn zero_entry(e: &mut CamFrameEntry) -> usize {
        let n = e.webp_bytes.len();
        e.webp_bytes.as_mut_slice().zeroize();
        e.webp_bytes.spare_capacity_mut().zeroize();
        n
    }

    /// Privacy interrupt: zeroes every held snapshot to `0x00`, then releases them all.
    /// Synchronous, no lock, no thread. Returns the number of bytes zeroed.
    pub fn purge_privacy_residue(&mut self) -> usize {
        let mut total = 0usize;
        for entry in self.frames.values_mut() {
            total += Self::zero_entry(entry);
        }
        self.wiped_bytes += total as u64;
        self.frames.clear();
        self.order.clear();
        self.used_bytes = 0;
        total
    }

    /// Wipes everything when `current_epoch` differs from the last privacy epoch seen, then
    /// stores it. Returns the number of bytes zeroed (0 when the epoch is unchanged).
    pub fn observe_privacy_epoch(&mut self, current_epoch: u64) -> usize {
        if current_epoch != self.last_epoch {
            self.last_epoch = current_epoch;
            self.purge_privacy_residue()
        } else {
            0
        }
    }

    /// Total snapshot bytes zeroed so far (replacement, eviction and privacy wipes).
    pub fn wiped_bytes(&self) -> u64 {
        self.wiped_bytes
    }
}

impl Drop for MultiCamRingBuffer {
    fn drop(&mut self) {
        self.purge_privacy_residue();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(idx: u32, bytes: Vec<u8>) -> CamFrameEntry {
        CamFrameEntry {
            cam_id: "cam-foh-1".into(),
            frame_idx: idx,
            width: 64,
            height: 64,
            webp_bytes: bytes,
        }
    }

    #[test]
    fn replaced_and_evicted_snapshots_are_zeroed_and_a_new_epoch_wipes_the_rest() {
        let mut ring = MultiCamRingBuffer::new(8192);
        for f in 0..10u32 {
            ring.push(entry(f, vec![0xAB; 2048]));
        }
        assert_eq!(ring.len(), 4);
        assert_eq!(ring.wiped_bytes(), 6 * 2048);

        ring.push(entry(9, vec![0xCD; 1024]));
        assert_eq!(ring.wiped_bytes(), 6 * 2048 + 2048);
        let replaced = ring.get("cam-foh-1", 9).expect("frame 9 held");
        assert_eq!(replaced.webp_bytes.len(), 1024);
        assert!(replaced.webp_bytes.iter().all(|&b| b == 0xCD));

        let mut bytes: Vec<u8> = Vec::with_capacity(64);
        bytes.extend_from_slice(&[0xAB; 48]);
        bytes.truncate(16);
        let mut local = entry(99, bytes);
        assert_eq!(MultiCamRingBuffer::zero_entry(&mut local), 16);
        assert_eq!(local.webp_bytes.len(), 16);
        assert!(local.webp_bytes.iter().all(|&b| b == 0));
        assert!(!local.webp_bytes.spare_capacity_mut().is_empty());
        for slot in local.webp_bytes.spare_capacity_mut().iter() {
            // zeroize wrote every spare slot, so each one is initialised.
            assert_eq!(unsafe { slot.assume_init_read() }, 0);
        }

        assert_eq!(ring.observe_privacy_epoch(0), 0);
        assert_eq!(ring.len(), 4);
        assert_eq!(ring.observe_privacy_epoch(1), 3 * 2048 + 1024);
        assert!(ring.is_empty());
        assert_eq!(ring.used_bytes(), 0);
        assert_eq!(ring.observe_privacy_epoch(1), 0);
    }
}
