//! The drone looks into a room before anybody goes.
use super::*;

impl Survivor {
    pub(super) fn looks_with_the_drone(&mut self, _signs: &Signs, _yaw: f32) -> Option<Vec<StepInput>> {
        None
    }
}
