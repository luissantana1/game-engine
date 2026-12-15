//! Reference runtime for characters made with the n64-character pipeline.
//!
//! ```no_run
//! use n64_anim::{Character, Pose, StateMachine};
//! let ch = Character::load_glb(&std::fs::read("farmer.glb").unwrap()).unwrap();
//! let mut sm = StateMachine::new(&ch, &std::fs::read_to_string("farmer.states.json").unwrap()).unwrap();
//! let mut pose = Pose::rest(&ch.skeleton);
//! // every frame:
//! sm.set_float("speed", 0.62);
//! let out = sm.update(&ch, 1.0 / 60.0);
//! for e in &out.events { println!("{} {}", e.clip, e.name); } // hit boxes, sounds, physics
//! sm.pose(&ch, &mut pose);
//! let joints = pose.joint_matrices(&ch.skeleton); // upload to the skinning UBO/SSBO
//! ```

pub mod model;
pub mod player;
pub mod state;

pub use model::{Character, Clip, Event, Pose, Skeleton};
pub use player::{ClipPlayer, FiredEvent};
pub use state::{Output, Param, StateMachine};
