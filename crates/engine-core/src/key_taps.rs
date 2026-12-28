//! Keeps quick key taps from being lost between simulation frames.
//!
//! The simulation reads the held keys once per frame (60 a second). A key
//! pressed and released between two reads would never be seen, and one let
//! go and pressed again would look held the whole time.

/// One player's keyboard, read once per simulation frame.
#[derive(Debug, Clone, Default)]
pub struct KeyTaps {
    held: u32,
    /// Pressed since the simulation last saw them.
    tapped: u32,
    /// What the simulation saw last.
    sent: u32,
}

impl KeyTaps {
    /// The keys held right now, after every key event.
    pub fn set(&mut self, held: u32) {
        self.tapped |= held & !self.held;
        self.held = held;
    }

    /// Forget everything (the window lost focus).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The buttons for the next simulation frame. A tap shows for at least
    /// one frame; a re-press first shows as released for one frame, so the
    /// simulation sees a new press.
    pub fn next_frame(&mut self) -> u32 {
        let again = self.tapped & self.sent;
        self.sent = (self.held | self.tapped) & !again;
        self.tapped = again;
        self.sent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const J: u32 = 1;
    const D: u32 = 2;

    #[test]
    fn a_held_key_is_seen_at_once_and_until_released() {
        let mut k = KeyTaps::default();
        k.set(J);
        assert_eq!([k.next_frame(), k.next_frame()], [J, J]);
        k.set(0);
        assert_eq!(k.next_frame(), 0);
    }

    #[test]
    fn a_tap_between_frames_is_not_lost() {
        let mut k = KeyTaps::default();
        k.set(J | D);
        k.set(D);
        assert_eq!([k.next_frame(), k.next_frame()], [J | D, D]);
    }

    #[test]
    fn a_quick_re_press_is_a_new_press() {
        let mut k = KeyTaps::default();
        k.set(J | D);
        k.next_frame();
        k.set(D);
        k.set(J | D);
        assert_eq!([k.next_frame(), k.next_frame()], [D, J | D]);
    }

    #[test]
    fn losing_focus_drops_pending_taps() {
        let mut k = KeyTaps::default();
        k.set(J);
        k.clear();
        assert_eq!(k.next_frame(), 0);
    }
}
