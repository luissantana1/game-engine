# Vulkanalia Animation System -- Full Multi-Phase Implementation Guide

## Overview

This document defines a complete, incremental animation system for a
Vulkan-based engine using Rust + Vulkanalia.

Phases: 1. Basic Transform Animation 2. Quaternion Rotation Upgrade 3.
Animation Blending 4. Multi-Animation System 5. Skeletal Animation (GPU
Skinning) 6. Fighting Game Frame System

------------------------------------------------------------------------

# Phase 1: Basic Transform Animation

## Goal

Animate position, rotation (Euler), and scale using keyframes.

## Keyframe

``` rust
pub struct Keyframe {
    pub time: f32,
    pub value: glam::Vec3,
}
```

## Animation

``` rust
pub struct Animation {
    pub position_keys: Vec<Keyframe>,
    pub rotation_keys: Vec<Keyframe>,
    pub scale_keys: Vec<Keyframe>,
    pub duration: f32,
}
```

## Player

``` rust
pub struct AnimationPlayer {
    pub time: f32,
    pub looping: bool,
}
```

## Interpolation

``` rust
fn lerp(a: glam::Vec3, b: glam::Vec3, t: f32) -> glam::Vec3 {
    a + (b - a) * t
}
```

## Model Matrix

``` rust
pub fn evaluate(anim: &Animation, time: f32) -> glam::Mat4 {
    let pos = anim.position_keys[0].value;
    let rot = anim.rotation_keys[0].value;
    let scale = anim.scale_keys[0].value;

    glam::Mat4::from_translation(pos)
        * glam::Mat4::from_euler(glam::EulerRot::XYZ, rot.x, rot.y, rot.z)
        * glam::Mat4::from_scale(scale)
}
```

------------------------------------------------------------------------

# Phase 2: Quaternion Rotation

## Replace Euler with Quaternions

``` rust
pub struct RotKeyframe {
    pub time: f32,
    pub value: glam::Quat,
}
```

## Slerp

``` rust
fn slerp(a: glam::Quat, b: glam::Quat, t: f32) -> glam::Quat {
    a.slerp(b, t)
}
```

------------------------------------------------------------------------

# Phase 3: Animation Blending

## Blend Two Animations

``` rust
fn blend(a: glam::Vec3, b: glam::Vec3, t: f32) -> glam::Vec3 {
    a * (1.0 - t) + b * t
}
```

## Usage

-   Idle → Run
-   Attack transitions

------------------------------------------------------------------------

# Phase 4: Multi Animation System

## Structure

``` rust
pub struct Animator {
    pub current: Animation,
    pub next: Option<Animation>,
    pub blend_time: f32,
}
```

------------------------------------------------------------------------

# Phase 5: Skeletal Animation (GPU Skinning)

## Vertex Data

``` rust
struct Vertex {
    position: [f32; 3],
    bone_ids: [u32; 4],
    weights: [f32; 4],
}
```

## Shader

``` glsl
mat4 skin =
    weight0 * bones[id0] +
    weight1 * bones[id1] +
    weight2 * bones[id2] +
    weight3 * bones[id3];
```

------------------------------------------------------------------------

# Phase 6: Fighting Game Frame System

## Frame Data

``` rust
pub struct FrameData {
    pub frame: u32,
    pub hitbox_active: bool,
}
```

## Timeline

``` rust
pub struct Move {
    pub frames: Vec<FrameData>,
}
```

## Usage

-   Sync hitboxes with animation frames
-   Frame-perfect gameplay

------------------------------------------------------------------------

# Vulkan Integration

## UBO

``` rust
#[repr(C)]
pub struct UBO {
    pub model: glam::Mat4,
}
```

## Update

``` rust
// Map memory and copy model matrix
```

------------------------------------------------------------------------

# Final Notes

-   Build each phase incrementally
-   Validate rendering before advancing
-   Keep CPU-driven first, then move to GPU

------------------------------------------------------------------------

# End of Document
