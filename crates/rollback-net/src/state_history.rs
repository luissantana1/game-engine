use std::collections::VecDeque;

pub struct StateEntry<T: Clone> {
    pub frame: u64,
    pub state: T,
    pub checksum: u64,
}

pub struct StateHistory<T: Clone> {
    max_frames: u32,
    buffer: VecDeque<StateEntry<T>>,
}

impl<T: Clone> StateHistory<T> {
    pub fn new(max_frames: u32) -> Self {
        Self {
            max_frames,
            buffer: VecDeque::with_capacity(max_frames as usize),
        }
    }

    pub fn push(&mut self, frame: u64, state: T, checksum: u64) {
        if self.buffer.len() >= self.max_frames as usize {
            self.buffer.pop_front();
        }
        self.buffer.push_back(StateEntry {
            frame,
            state,
            checksum,
        });
    }

    pub fn get(&self, frame: u64) -> Option<&StateEntry<T>> {
        self.buffer.iter().find(|e| e.frame == frame)
    }

    pub fn latest(&self) -> Option<&StateEntry<T>> {
        self.buffer.back()
    }

    pub fn latest_mut(&mut self) -> Option<&mut StateEntry<T>> {
        self.buffer.back_mut()
    }

    pub fn earliest(&self) -> Option<&StateEntry<T>> {
        self.buffer.front()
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
