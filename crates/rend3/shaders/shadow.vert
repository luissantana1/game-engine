#version 450

layout(location = 0) in vec3 inPosition;

layout(push_constant) uniform PushConstants {
    mat4 model;
} pc;

layout(binding = 0) uniform SceneUBO {
    mat4 view;
    mat4 proj;
    vec4 ambient;
    vec4 light_positions[8];
    vec4 light_colors[8];
    uint light_count;
    uint shadow_enabled;
    mat4 light_space;
} scene;

void main() {
    gl_Position = scene.light_space * pc.model * vec4(inPosition, 1.0);
}
