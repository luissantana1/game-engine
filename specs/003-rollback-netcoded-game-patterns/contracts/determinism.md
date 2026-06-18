# Determinism Contract

## Core Rule

Given the same sequence of inputs on the same frame, ALL peers MUST produce identical game state.

## Requirements

### 1. Component Registration Completeness

EVERY component attached to a rollback entity MUST be registered:

```rust
// Required registrations for a Player entity:
rollback_component_with_copy::<Player>();     // marker + handle
rollback_component_with_clone::<Transform>(); // position
rollback_component_with_copy::<MoveDir>();    // facing direction
rollback_component_with_copy::<BulletReady>();// cooldown
rollback_component_with_clone::<Sprite>();    // visual (needed on restore!)
```

**Failure mode**: Missing registration causes entities to be restored without that component after rollback, leading to invisible entities, missing functionality, or crashes.

### 2. System Ordering

All systems in the rollback schedule MUST have explicit ordering:

```rust
// CORRECT:
.add_systems(
    GgrsSchedule,
    (
        move_players,
        reload_bullet,
        fire_bullets.after(move_players).after(reload_bullet),
        move_bullets.after(fire_bullets),
        kill_players.after(move_bullets).after(move_players),
    ),
);

// WRONG — non-deterministic order:
.add_systems(
    GgrsSchedule,
    (move_players, fire_bullets),  // ambiguous! could run in any order
);
```

**Failure mode**: Different peers execute systems in different orders → diverging state.

### 3. Floating-Point Determinism

```rust
// AVOID:
let x = f32::NAN;           // NaN is not equal to itself
let y = -0.0f32;            // -0.0 != 0.0 in hashing
let z = f32::INFINITY;      // Infinity may behave differently across hardware

// USE:
assert!(value.is_finite());  // guard in checksum functions
let bits = value.to_bits();  // hash the integer representation
```

**Failure mode**: NaN or -0.0 produce different hashes on different peers → false desync detection.

### 4. No Undefined Behavior

- No use of `HashMap` iteration order (non-deterministic between runs)
- No use of system time (`Instant::now()`, `SystemTime::now()`)
- No use of cryptographic randomness (`thread_rng()` without seed)
- No use of `unsafe` that reads uninitialized memory

### 5. Checksum Functions

Every checksum function MUST:
- Handle only finite values (assert or clamp)
- Hash the bit representation (`to_bits()`) not the float value
- Use `checksum_hasher()` (not `DefaultHasher`, which may change between Rust versions)
- Be consistent across all platforms (x86, ARM, wasm)

```rust
pub fn checksum_hasher() -> impl Hasher {
    // Use a fixed algorithm (e.g., SipHash-2-4 with known key)
    // NOT DefaultHasher (algorithm is unspecified)
    SipHasher::new_with_keys(0, 0)  // fixed keys for determinism
}

pub fn checksum_transform(transform: &Transform) -> u64 {
    let mut hasher = checksum_hasher();
    assert!(transform.is_finite(), "Transform must not contain NaN/Inf");
    transform.translation.x.to_bits().hash(&mut hasher);
    transform.translation.y.to_bits().hash(&mut hasher);
    transform.translation.z.to_bits().hash(&mut hasher);
    // ... more fields
    hasher.finish()
}
```

### 6. Fixed Timestep

Rollback schedule MUST use a fixed timestep (not wall-clock):

```rust
// CORRECT for rollback schedule:
const FIXED_DT: f32 = 1.0 / 60.0;  // always 1/60
transform.translation += direction * MOVE_SPEED * FIXED_DT;

// WRONG for rollback schedule:
transform.translation += direction * MOVE_SPEED * time.delta_secs();  // varies per frame
```

### 7. RNG in Rollback

If RNG is used, it MUST be deterministic and its state MUST be part of the saved/restored game state:

```rust
pub struct DeterministicRng {
    state: u64,
}

impl DeterministicRng {
    pub fn new(seed: u64) -> Self { Self { state: seed } }
    
    pub fn next_u32(&mut self) -> u32 {
        // Simple LCG (do not use for security, but deterministic enough for gameplay)
        self.state = self.state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.state >> 32) as u32
    }
}

// Include in WorldSnapshot:
pub struct GameState {
    pub rng: DeterministicRng,
    // ...
}
```

## Checklist for Adding a New Component to Rollback

1. [ ] Implement `Clone` (or `Copy`) for the component
2. [ ] Register with `rollback_component_with_clone::<T>()` or `rollback_component_with_copy::<T>()`
3. [ ] If it affects game state, implement `checksum_component::<T>()`
4. [ ] Verify synctest passes for 1000+ frames with the component active
5. [ ] Verify the component's initial state is set correctly in `spawn` (not in a separate system)
