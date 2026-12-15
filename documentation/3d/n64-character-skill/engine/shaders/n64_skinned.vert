#version 450
// N64-style skinned character, vertex stage (Vulkan GLSL).
// Vertex inputs map 1:1 to the glTF attributes written by assemble.py.
layout(location = 0) in vec3  inPosition; // POSITION   (R32G32B32_SFLOAT)
layout(location = 1) in vec3  inNormal;   // NORMAL     (R32G32B32_SFLOAT)
layout(location = 2) in vec4  inColor;    // COLOR_0    (R32G32B32A32_SFLOAT, LINEAR colour)
layout(location = 3) in uvec4 inJoints;   // JOINTS_0   (R8G8B8A8_UINT)
layout(location = 4) in vec4  inWeights;  // WEIGHTS_0  (R32G32B32A32_SFLOAT)
layout(location = 5) in vec2  inUV;       // TEXCOORD_0 (R32G32_SFLOAT; bind zeros for untextured primitives)

layout(set = 0, binding = 0) uniform Frame {
    mat4 viewProj;
    vec4 lightDir;    // xyz: unit vector pointing TOWARD the light, world space
    vec4 lightParams; // x: ambient (0.55), y: diffuse (0.45). Shading is already baked into COLOR_0, keep it soft.
} frame;

// One buffer per character instance: Pose::joint_matrices() from the n64_anim crate.
layout(set = 1, binding = 0) readonly buffer Joints { mat4 joints[]; };

layout(push_constant) uniform Push {
    mat4 model;      // character placement in the world
    uint blendMode;  // 0 = vertex colour, 1 = decal over vertex colour, 2 = multiply (tiled cloth)
    uint flags;      // bit 0: N64 3-point texture filter (needs a NEAREST sampler)
} pc;

layout(location = 0) out vec4  vColor;
layout(location = 1) out vec2  vUV;
layout(location = 2) out float vLight; // Gouraud: lighting computed per vertex, like the N64

void main() {
    mat4 skin = inWeights.x * joints[inJoints.x]
              + inWeights.y * joints[inJoints.y]
              + inWeights.z * joints[inJoints.z]
              + inWeights.w * joints[inJoints.w];
    mat4 world = pc.model * skin;
    gl_Position = frame.viewProj * world * vec4(inPosition, 1.0);
    vec3 n = normalize(mat3(world) * inNormal);
    vLight = frame.lightParams.x + frame.lightParams.y * max(dot(n, frame.lightDir.xyz), 0.0);
    vColor = inColor;
    vUV = inUV;
}
