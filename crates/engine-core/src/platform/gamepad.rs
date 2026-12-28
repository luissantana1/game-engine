//! Gamepads through SDL3: hot-plugging, the community mapping database
//! built into SDL, and the same button layout on every controller.

use sdl3::GamepadSubsystem;
use sdl3::event::Event;
use sdl3::gamepad::{Axis, Button, Gamepad};
use sdl3::joystick::JoystickId;

use std::time::Instant;

use super::mapping::{DownFlick, PadState, pad_bits};

/// A controller was plugged in or unplugged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PadEvent {
    Connected(String),
    Disconnected(String),
}

pub struct Gamepads {
    subsystem: GamepadSubsystem,
    pump: sdl3::EventPump,
    /// Each pad with its stick-flick tracker, in connection order.
    pads: Vec<(JoystickId, Gamepad, DownFlick)>,
    clock: Instant,
}

impl Gamepads {
    pub fn new(sdl: &sdl3::Sdl) -> Result<Self, String> {
        let subsystem = sdl.gamepad().map_err(|e| e.to_string())?;
        let pump = sdl.event_pump().map_err(|e| e.to_string())?;
        Ok(Self {
            subsystem,
            pump,
            pads: Vec::new(),
            clock: Instant::now(),
        })
    }

    /// Process SDL events (plug / unplug) and track stick flicks. Call once
    /// per frame. SDL also reports controllers that were already connected
    /// at start-up as "added", on the first call.
    pub fn poll(&mut self) -> Vec<PadEvent> {
        let mut events = Vec::new();
        let sdl_events: Vec<Event> = self.pump.poll_iter().collect();
        for ev in sdl_events {
            match ev {
                Event::GamepadAdded { which, .. } => self.open(which, &mut events),
                Event::GamepadRemoved { which, .. } => {
                    if let Some(i) = self.pads.iter().position(|(id, ..)| *id == which) {
                        let (_, pad, _) = self.pads.remove(i);
                        let name = pad.name().unwrap_or_else(|| "gamepad".into());
                        tracing::info!("gamepad disconnected: {name}");
                        events.push(PadEvent::Disconnected(name));
                    }
                }
                _ => {}
            }
        }
        let now_ms = self.clock.elapsed().as_millis() as u64;
        for (_, pad, flick) in &mut self.pads {
            flick.update(pad.axis(Axis::LeftY), now_ms);
        }
        events
    }

    fn open(&mut self, which: JoystickId, events: &mut Vec<PadEvent>) {
        if self.pads.iter().any(|(id, ..)| *id == which) {
            return;
        }
        match self.subsystem.open(which) {
            Ok(pad) => {
                let name = pad.name().unwrap_or_else(|| "gamepad".into());
                tracing::info!("gamepad connected: {name}");
                events.push(PadEvent::Connected(name));
                self.pads.push((which, pad, DownFlick::default()));
            }
            Err(e) => tracing::warn!("could not open gamepad: {e}"),
        }
    }

    pub fn count(&self) -> usize {
        self.pads.len()
    }

    /// Input bits from the `index`-th connected gamepad (in connection
    /// order), or 0 if there is none.
    pub fn pad_bits(&self, index: usize) -> u16 {
        self.pads
            .get(index)
            .map_or(0, |(_, pad, flick)| pad_bits(&read_state(pad, flick)))
    }

    /// Input bits from every connected gamepad combined (one local player).
    pub fn input_bits(&self) -> u16 {
        self.pads.iter().fold(0, |bits, (_, pad, flick)| {
            bits | pad_bits(&read_state(pad, flick))
        })
    }
}

fn read_state(pad: &Gamepad, flick: &DownFlick) -> PadState {
    PadState {
        dpad_up: pad.button(Button::DPadUp),
        dpad_down: pad.button(Button::DPadDown),
        dpad_left: pad.button(Button::DPadLeft),
        dpad_right: pad.button(Button::DPadRight),
        south: pad.button(Button::South),
        west: pad.button(Button::West),
        left_shoulder: pad.button(Button::LeftShoulder),
        right_shoulder: pad.button(Button::RightShoulder),
        trigger: pad
            .axis(Axis::TriggerLeft)
            .max(pad.axis(Axis::TriggerRight)),
        left_x: pad.axis(Axis::LeftX),
        left_y: pad.axis(Axis::LeftY),
        stick_flicked_down: flick.flicked(),
    }
}
