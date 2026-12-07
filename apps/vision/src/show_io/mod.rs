//! Sandbox show output bridges: loopback/RFC1918 OSC 1.0 UDP, sACN E1.31 (`:5568`),
//! Art-Net 4 (`:6454`), Spout2/Syphon GPU sharing, local NDI Video+Alpha broadcast,
//! and OpenXR `STAGE` reference anchors.

pub mod artnet_udp;
pub mod gpu_share;
pub mod ndi_stream;
pub mod openxr_bridge;
pub mod osc_udp;
pub mod psn_udp;
pub mod sacn_udp;

use std::collections::BTreeMap;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use crate::dmx_engine::packer::pack_universe_16bit;
use crate::dmx_engine::DmxFixturePatch;
use crate::live_loop::DmxOutputBus;

pub use artnet_udp::{encode_artdmx_packet, ArtnetUdpSender, ARTNET_PACKET_LEN, ARTNET_PORT};
pub use gpu_share::{build_zero_copy_descriptor, GpuShareBackend, ZeroCopyTextureDesc};
pub use ndi_stream::{pack_ndi_video_alpha, NdiVideoAlphaFrame};
pub use openxr_bridge::{map_to_openxr_sandbox_space, XrSandboxAnchorFrame, XrSandboxAnchorPose};
pub use osc_udp::{decode_osc_message, encode_osc_message, OscArg, OscUdpBridge, DEFAULT_OSC_ADDR};
pub use psn_udp::{
    decode_psn_data_packet, encode_psn_data_packet, PsnTrackerSample, PsnUdpSender,
    PSN_MULTICAST_IPV4, PSN_PORT,
};
pub use sacn_udp::{
    encode_sacn_packet, encode_sacn_pap_packet, encode_sacn_sync_packet, DmxPulseStretcher,
    SacnUdpSender, SACN_PACKET_LEN, SACN_PORT,
};

/// Bounded 60 Hz DMX sender thread publishing `DmxOutputBus` frames to sACN and/or Art-Net.
pub struct ShowDmxSenderThread {
    stop_flag: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl ShowDmxSenderThread {
    pub fn spawn(
        bus: Arc<DmxOutputBus>,
        patches: Vec<DmxFixturePatch>,
        mut sacn: Option<SacnUdpSender>,
        mut artnet: Option<ArtnetUdpSender>,
    ) -> Self {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&stop_flag);
        let handle = std::thread::spawn(move || {
            while !stop.load(Ordering::Acquire) {
                let snap = bus.read_snapshot();
                if !snap.is_empty() {
                    let mut by_univ: BTreeMap<u16, Vec<(DmxFixturePatch, crate::dmx_engine::DmxChannelState)>> =
                        BTreeMap::new();
                    for (idx, out) in snap.iter().enumerate() {
                        if let Some(p) = patches.get(idx) {
                            if (1..=63).contains(&p.universe) && !p.is_pyro {
                                by_univ.entry(p.universe).or_default().push((p.clone(), out.state));
                            }
                        }
                    }
                    let mut sent_any = false;
                    for (univ, entries) in by_univ {
                        if let Ok(packed) = pack_universe_16bit(univ, &entries) {
                            if let Some(s) = sacn.as_mut() {
                                let _ = s.send_universe(&packed);
                            }
                            if let Some(a) = artnet.as_mut() {
                                let _ = a.send_universe(&packed);
                            }
                            sent_any = true;
                        }
                    }
                    if sent_any {
                        if let Some(s) = sacn.as_mut() {
                            let _ = s.send_sync(1);
                        }
                        if let Some(a) = artnet.as_mut() {
                            let _ = a.send_sync();
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(16));
            }
        });
        Self {
            stop_flag,
            handle: Some(handle),
        }
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for ShowDmxSenderThread {
    fn drop(&mut self) {
        self.stop();
    }
}
