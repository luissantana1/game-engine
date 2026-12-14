use crate::peer::{PeerId, PlayerInput};

/// Inputs for one simulation frame: the local player's input plus any remote
/// players' inputs.
pub struct FrameInputs {
    pub frame: u64,
    pub local: PlayerInput,
    pub remote: Vec<(PeerId, PlayerInput)>,
}
