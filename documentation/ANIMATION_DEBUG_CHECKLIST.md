# ANIMATION_DEBUG_CHECKLIST

## Objective

The supplied glTF assets have already been verified to animate correctly
in standard glTF viewers.

Assume the model, skeleton, animations, inverse bind matrices, and
weights are correct. The bug is inside the engine implementation.

## Expected Pipeline

Animation Clip → Sample Animation → Update Local TRS → Build Local
Matrices → Build Global Matrices → Compute Skin Matrices → Upload Joint
Palette → GPU Vertex Skinning → Render

------------------------------------------------------------------------

## Stage 1 -- glTF Loading

-   Verify nodes, skins, joints, animations, samplers, inverse bind
    matrices.
-   Joint count == inverse bind matrix count.
-   Quaternions normalized.
-   Node ↔ joint mapping preserved.

## Stage 2 -- Skeleton Construction

-   Correct parent/child hierarchy.
-   Root has no parent.
-   No cycles.
-   Skin references correct joints.

## Stage 3 -- Animation Sampling

-   Translation: LERP
-   Scale: LERP
-   Rotation: SLERP
-   Normalize quaternions after interpolation.

## Stage 4 -- Local Matrix

Build using:

Translation \* Rotation \* Scale

Never use Scale \* Rotation \* Translation.

## Stage 5 -- Global Matrix

Root.global = Root.local

Child.global = Parent.global \* Child.local

Never compute children independently.

## Stage 6 -- Skin Matrix

JointMatrix = GlobalJoint \* InverseBindMatrix

Never reverse multiplication order.

## Stage 7 -- Joint Palette

One matrix per joint.

-   No NaN
-   No Inf
-   Correct ordering
-   Updated every frame

## Stage 8 -- GPU Upload

Verify:

-   std140/std430 alignment
-   Matrix transpose
-   Descriptor binding
-   Buffer updated every frame

## Stage 9 -- Vertex Attributes

Verify:

-   JOINTS_0 read as integers
-   WEIGHTS_0 normalized
-   Correct vertex layout

## Stage 10 -- Vertex Shader

skin = w0*joint\[j0\] + w1*joint\[j1\] + w2*joint\[j2\] + w3*joint\[j3\]

position = skin \* vec4(position,1)

Normals transformed correctly.

## Stage 11 -- Coordinate System

glTF:

-   Right-handed
-   Y-up
-   Column-major

Ensure conversion occurs only once.

## Stage 12 -- Matrix Convention

Using glam:

global = parent \* local

Never local \* parent.

## Stage 13 -- Quaternion Bugs

-   Wrong component order
-   Not normalized
-   Linear interpolation
-   Wrong handedness

## Stage 14 -- Skin Selection

Mesh → Skin → Joint List

Verify the correct skin is attached.

## Stage 15 -- Multiple Animations

Ensure only intended animation writes to the skeleton.

## Stage 16 -- Floating Point Corruption

Log:

-   Translation
-   Rotation
-   Scale
-   Local Matrix
-   Global Matrix
-   Joint Matrix

Search for NaN, Inf, or huge values.

## Stage 17 -- Debug Skeleton

Render bones only.

-   Skeleton correct + mesh broken → GPU skinning bug.
-   Skeleton broken → CPU animation bug.

## Stage 18 -- CPU Skinning

Implement temporary CPU skinning.

If CPU works but GPU fails, inspect upload/shader.

## Stage 19 -- Identity Tests

-   Disable animation → Bind pose.
-   Identity joint palette.
-   Identity inverse bind matrices.

## Stage 20 -- Logging

Log every pipeline stage until the first incorrect value appears.

# Top 20 Most Common Bugs

1.  Wrong Parent \* Local order.
2.  Wrong Global \* InverseBind order.
3.  Node index != joint index confusion.
4.  Matrix transpose during upload.
5.  Row-major vs column-major mismatch.
6.  Quaternion LERP instead of SLERP.
7.  Quaternion not normalized.
8.  Wrong TRS multiplication.
9.  Weights not normalized.
10. JOINTS read as floats.
11. std140/std430 alignment issues.
12. Wrong skin assigned.
13. Broken hierarchy.
14. Double coordinate conversion.
15. Wrong inverse bind matrices.
16. Upload before animation update.
17. Descriptor bound to stale buffer.
18. Using local instead of global matrices.
19. Applying animation to wrong node.
20. Bone remapping bug.

# Recommended Debug Order

1.  Skeleton hierarchy
2.  Animation sampling
3.  Local matrices
4.  Global matrices
5.  Inverse bind matrices
6.  Joint palette
7.  GPU upload
8.  Vertex shader
9.  CPU vs GPU skinning
10. Skeleton-only rendering
