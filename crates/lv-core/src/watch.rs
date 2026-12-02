//! Model-independent privacy epoch guard (`EpochWatch` / `VisionAbort`).
//!
//! Promoted out of `siglip2::tower` so `gemma_vision`, `gemma_embed`, `lv-screen`,
//! and `lv-planar` share one abort signal without coupling to SigLIP2.

use std::sync::atomic::{AtomicU64, Ordering};

/// 판독을 그만둔 까닭. `anyhow::Error` 로 감싸 올라오므로 [`VisionAbort::of`] 로 알아본다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisionAbort {
    /// 인코딩 도중 개인 화면 세대가 바뀌었다: 이 프레임은 민감한 화면일 수 있으니 결과를 내지 않는다.
    PrivacyLocked,
}

impl std::fmt::Display for VisionAbort {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the privacy epoch changed during the vision pass")
    }
}

impl std::error::Error for VisionAbort {}

impl VisionAbort {
    /// `err` 가 이 중단인가.
    pub fn of(err: &anyhow::Error) -> Option<VisionAbort> {
        err.downcast_ref::<VisionAbort>().copied()
    }
}

/// 개인 화면 세대 감시: 프레임을 받을 때 읽은 세대(`captured`)가 지금도 같은지 본다.
/// 개인 화면 잠금이 `epoch` 를 올리면 그 전에 받은 프레임의 인코딩은 다음 경계에서 멈춘다.
#[derive(Clone, Copy, Debug)]
pub struct EpochWatch<'a> {
    pub epoch: &'a AtomicU64,
    pub captured: u64,
}

impl<'a> EpochWatch<'a> {
    pub fn new(epoch: &'a AtomicU64, captured: u64) -> EpochWatch<'a> {
        EpochWatch { epoch, captured }
    }

    /// 지금 세대를 읽어 둔다 (프레임을 받을 때 부른다).
    pub fn capture(epoch: &'a AtomicU64) -> EpochWatch<'a> {
        EpochWatch {
            epoch,
            captured: epoch.load(Ordering::Acquire),
        }
    }

    pub fn is_current(&self) -> bool {
        self.epoch.load(Ordering::Acquire) == self.captured
    }

    pub fn check(&self) -> std::result::Result<(), VisionAbort> {
        if self.is_current() {
            Ok(())
        } else {
            Err(VisionAbort::PrivacyLocked)
        }
    }
}
