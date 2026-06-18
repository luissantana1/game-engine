use ecs_core::world::World;

use crate::input_buffer::FrameInputs;

pub const FIXED_DT: f32 = 1.0 / 60.0;

/// Metadata passed to every rollback system so it can behave differently
/// during normal advance vs rollback/re-simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameMeta {
    pub frame: u64,
    pub is_rollback: bool,
}

pub type SystemFn = Box<dyn FnMut(&mut World, &FrameInputs, &FrameMeta) -> u64>;

pub struct SystemLabel {
    name: &'static str,
    after: Vec<&'static str>,
    before: Vec<&'static str>,
}

impl SystemLabel {
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            after: Vec::new(),
            before: Vec::new(),
        }
    }

    pub fn after(mut self, other: &'static str) -> Self {
        self.after.push(other);
        self
    }

    pub fn before(mut self, other: &'static str) -> Self {
        self.before.push(other);
        self
    }

    pub fn name(&self) -> &'static str {
        self.name
    }
}

pub struct SystemEntry {
    pub label: SystemLabel,
    pub system: SystemFn,
}

impl SystemEntry {
    pub fn new(label: SystemLabel, system: SystemFn) -> Self {
        Self { label, system }
    }
}

pub struct RollbackSchedule {
    systems: Vec<SystemEntry>,
}

impl RollbackSchedule {
    pub fn new() -> Self {
        Self {
            systems: Vec::new(),
        }
    }

    pub fn add_system(&mut self, label: SystemLabel, system: SystemFn) -> &mut Self {
        self.systems.push(SystemEntry::new(label, system));
        self
    }

    pub fn run(&mut self, world: &mut World, inputs: &FrameInputs, meta: &FrameMeta) -> u64 {
        let mut checksum = 0u64;
        for entry in &mut self.systems {
            checksum = checksum.wrapping_add((entry.system)(world, inputs, meta));
        }
        checksum
    }

    pub fn system_count(&self) -> usize {
        self.systems.len()
    }

    pub fn system_labels(&self) -> Vec<&str> {
        self.systems.iter().map(|e| e.label.name()).collect()
    }
}

#[macro_export]
macro_rules! system {
    ($name:expr, $func:expr) => {
        $crate::schedule::SystemEntry {
            label: $crate::schedule::SystemLabel::new($name),
            system: Box::new($func),
        }
    };
}

impl Default for RollbackSchedule {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::peer::PlayerInput;

    fn dummy_inputs(frame: u64) -> FrameInputs {
        FrameInputs {
            frame,
            local: PlayerInput {
                buttons: 0,
                analog_x: 0.0,
                analog_y: 0.0,
            },
            remote: vec![],
        }
    }

    #[test]
    fn test_empty_schedule_run() {
        let mut schedule = RollbackSchedule::new();
        let mut world = World::new();
        let inputs = dummy_inputs(1);
        let meta = FrameMeta {
            frame: 1,
            is_rollback: false,
        };
        let checksum = schedule.run(&mut world, &inputs, &meta);
        assert_eq!(checksum, 0);
        assert_eq!(schedule.system_count(), 0);
    }

    #[test]
    fn test_schedule_with_one_system() {
        let mut schedule = RollbackSchedule::new();
        schedule.add_system(
            SystemLabel::new("test"),
            Box::new(
                |world: &mut World, _inputs: &FrameInputs, _meta: &FrameMeta| {
                    world.spawn(());
                    1
                },
            ),
        );
        let mut world = World::new();
        let inputs = dummy_inputs(1);
        let meta = FrameMeta {
            frame: 1,
            is_rollback: false,
        };
        let checksum = schedule.run(&mut world, &inputs, &meta);
        assert_eq!(checksum, 1);
        assert_eq!(schedule.system_count(), 1);
    }

    #[test]
    fn test_schedule_runs_systems_in_order() {
        use std::cell::Cell;
        use std::rc::Rc;
        let mut schedule = RollbackSchedule::new();
        let order = Rc::new(Cell::new(0u32));
        let order1 = order.clone();
        schedule.add_system(
            SystemLabel::new("first"),
            Box::new(move |_: &mut World, _: &FrameInputs, _: &FrameMeta| {
                order1.set(1);
                0
            }),
        );
        let order2 = order.clone();
        schedule.add_system(
            SystemLabel::new("second"),
            Box::new(move |_: &mut World, _: &FrameInputs, _: &FrameMeta| {
                assert_eq!(order2.get(), 1, "first should run before second");
                order2.set(2);
                0
            }),
        );
        let mut world = World::new();
        let inputs = dummy_inputs(1);
        let meta = FrameMeta {
            frame: 1,
            is_rollback: false,
        };
        schedule.run(&mut world, &inputs, &meta);
        assert_eq!(order.get(), 2);
    }

    #[test]
    fn test_system_labels() {
        let mut schedule = RollbackSchedule::new();
        schedule.add_system(
            SystemLabel::new("move").after("read_input"),
            Box::new(|_: &mut World, _: &FrameInputs, _: &FrameMeta| 0),
        );
        schedule.add_system(
            SystemLabel::new("shoot").after("move").before("animate"),
            Box::new(|_: &mut World, _: &FrameInputs, _: &FrameMeta| 0),
        );
        let labels = schedule.system_labels();
        assert_eq!(labels, vec!["move", "shoot"]);
    }

    #[test]
    fn test_macro_creates_system_entry() {
        let entry = system!("test", |_: &mut World, _: &FrameInputs, _: &FrameMeta| 0u64);
        assert_eq!(entry.label.name(), "test");
    }

    #[test]
    fn test_frame_meta_passed_to_systems() {
        use std::cell::Cell;
        use std::rc::Rc;
        let mut schedule = RollbackSchedule::new();
        let seen = Rc::new(Cell::new(None));
        let seen_clone = seen.clone();
        schedule.add_system(
            SystemLabel::new("observer"),
            Box::new(move |_: &mut World, _: &FrameInputs, meta: &FrameMeta| {
                seen_clone.set(Some(*meta));
                0
            }),
        );
        let mut world = World::new();
        let inputs = dummy_inputs(7);
        let meta = FrameMeta {
            frame: 7,
            is_rollback: true,
        };
        schedule.run(&mut world, &inputs, &meta);
        assert_eq!(seen.get(), Some(meta));
    }
}
