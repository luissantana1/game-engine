//! The SDL gamepad path end to end, with a virtual controller: no hardware
//! needed, so this runs in CI too.
#![cfg(feature = "sdl")]

use engine_core::platform::gamepad::{Gamepads, PadEvent};
use rollback_net::input::{INPUT_ATTACK, INPUT_JUMP, INPUT_LEFT, INPUT_UP};
use sdl3::gamepad::{Axis, Button};
use sdl3::joystick::{JoystickType, VirtualJoystickDescription};

#[test]
fn virtual_gamepad_plug_input_unplug() {
    sdl3::hint::set("SDL_NO_SIGNAL_HANDLERS", "1");
    let sdl = sdl3::init().expect("SDL init");
    let joysticks = sdl.joystick().expect("joystick subsystem");
    let mut pads = Gamepads::new(&sdl).expect("gamepad subsystem");
    pads.poll();
    let before = pads.count();

    // Buttons South (0) .. DPadRight (14) and axes LeftX (0), LeftY (1):
    // contiguous, so virtual indices equal SDL's gamepad enum values.
    let buttons = [
        Button::South,
        Button::East,
        Button::West,
        Button::North,
        Button::Back,
        Button::Guide,
        Button::Start,
        Button::LeftStick,
        Button::RightStick,
        Button::LeftShoulder,
        Button::RightShoulder,
        Button::DPadUp,
        Button::DPadDown,
        Button::DPadLeft,
        Button::DPadRight,
    ];
    let desc = VirtualJoystickDescription::new()
        .name("Virtual Test Pad")
        .joystick_type(JoystickType::Gamepad)
        .with_axes([Axis::LeftX, Axis::LeftY])
        .with_buttons(buttons);
    let connection = joysticks
        .attach_virtual_joystick(desc)
        .expect("attach virtual gamepad");

    let events = pads.poll();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, PadEvent::Connected(n) if n.contains("Virtual Test Pad"))),
        "no connect event: {events:?}"
    );
    assert_eq!(pads.count(), before + 1);
    assert_eq!(pads.input_bits(), 0, "a resting pad gives no input");

    // Stick up (negative Y), D-pad left, south (jump) and west (attack).
    let stick = joysticks
        .open(connection.id())
        .expect("open virtual joystick");
    stick.set_virtual_axis(1, -32768).unwrap();
    stick
        .set_virtual_button(Button::DPadLeft.to_ll().0 as u32, true)
        .unwrap();
    stick
        .set_virtual_button(Button::South.to_ll().0 as u32, true)
        .unwrap();
    stick
        .set_virtual_button(Button::West.to_ll().0 as u32, true)
        .unwrap();
    pads.poll();
    assert_eq!(
        pads.input_bits(),
        INPUT_UP | INPUT_LEFT | INPUT_JUMP | INPUT_ATTACK
    );

    stick.set_virtual_axis(1, 0).unwrap();
    stick
        .set_virtual_button(Button::DPadLeft.to_ll().0 as u32, false)
        .unwrap();
    stick
        .set_virtual_button(Button::South.to_ll().0 as u32, false)
        .unwrap();
    stick
        .set_virtual_button(Button::West.to_ll().0 as u32, false)
        .unwrap();
    pads.poll();
    assert_eq!(pads.input_bits(), 0);

    drop(stick);
    drop(connection);
    let events = pads.poll();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, PadEvent::Disconnected(_))),
        "no disconnect event: {events:?}"
    );
    assert_eq!(pads.count(), before);
}
