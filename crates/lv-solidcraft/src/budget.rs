use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::SolidCraftError;

/// Cooperative deterministic fuel budget & atomic cancellation token guarding every
/// long-running CAD/sketch/tessellation loop against runaway cost without requiring
/// `catch_unwind` (safe even under `panic = "abort"` release builds).
#[derive(Clone, Debug)]
pub struct FuelAndCancelToken {
    initial_fuel: u64,
    remaining_fuel: u64,
    cancel_flag: Option<Arc<AtomicBool>>,
}

impl Default for FuelAndCancelToken {
    fn default() -> Self {
        Self::new(10_000_000)
    }
}

impl FuelAndCancelToken {
    pub fn new(budget: u64) -> Self {
        Self {
            initial_fuel: budget,
            remaining_fuel: budget,
            cancel_flag: None,
        }
    }

    pub fn with_cancel_flag(budget: u64, cancel_flag: Arc<AtomicBool>) -> Self {
        Self {
            initial_fuel: budget,
            remaining_fuel: budget,
            cancel_flag: Some(cancel_flag),
        }
    }

    /// Consumes `cost` fuel units and checks cooperative cancellation.
    #[inline]
    pub fn consume(&mut self, cost: u64) -> Result<(), SolidCraftError> {
        if let Some(flag) = &self.cancel_flag {
            if flag.load(Ordering::Acquire) {
                return Err(SolidCraftError::Cancelled);
            }
        }
        if self.remaining_fuel < cost {
            self.remaining_fuel = 0;
            return Err(SolidCraftError::FuelExhausted {
                initial: self.initial_fuel,
                requested: cost,
            });
        }
        self.remaining_fuel -= cost;
        Ok(())
    }

    pub fn cancel(&self) {
        if let Some(flag) = &self.cancel_flag {
            flag.store(true, Ordering::Release);
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel_flag
            .as_ref()
            .is_some_and(|f| f.load(Ordering::Acquire))
    }

    pub fn remaining(&self) -> u64 {
        self.remaining_fuel
    }

    pub fn consumed(&self) -> u64 {
        self.initial_fuel.saturating_sub(self.remaining_fuel)
    }
}
