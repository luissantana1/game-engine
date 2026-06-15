use crate::peer::{PeerId, PlayerInput};
use std::collections::VecDeque;

pub struct FrameInputs {
    pub frame: u64,
    pub local: PlayerInput,
    pub remote: Vec<(PeerId, PlayerInput)>,
}

pub struct InputBuffer {
    max_frames: u32,
    buffer: VecDeque<FrameInputs>,
}

impl InputBuffer {
    pub fn new(max_frames: u32) -> Self {
        Self {
            max_frames,
            buffer: VecDeque::with_capacity(max_frames as usize),
        }
    }

    pub fn push(&mut self, inputs: FrameInputs) {
        if self.buffer.len() >= self.max_frames as usize {
            self.buffer.pop_front();
        }
        self.buffer.push_back(inputs);
    }

    pub fn get(&self, frame: u64) -> Option<&FrameInputs> {
        self.buffer.iter().find(|f| f.frame == frame)
    }

    pub fn latest_frame(&self) -> Option<u64> {
        self.buffer.back().map(|f| f.frame)
    }

    pub fn len(&self) -> usize {
        self.buffer.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buffer.is_empty()
    }

    pub fn clear(&mut self) {
        self.buffer.clear();
    }
}
