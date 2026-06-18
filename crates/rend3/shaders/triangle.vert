#version 450

layout(location = 0) in vec3 inPosition;
layout(location = 1) in vec3 inNormal;
layout(location = 2) in vec2 inTexCoord;

layout(push_constant) uniform PushConstants {
    mat4 model;
    vec4 base_color;
    float metallic;
    float roughness;
} pc;

layout(binding = 0) uniform SceneUBO {
    mat4 view;
    mat4 proj;
    vec4 ambient;
    vec4 light_positions[8];
    vec4 light_colors[8];
    uint light_count;
    uint shadow_enabled;
    uint screen_width;
    uint screen_height;
    uint tiles_x;
    uint tiles_y;
    uint tile_size;
    uint _pad;
    mat4 light_space;
} scene;

layout(location = 0) out vec4 fragColor;
layout(location = 1) out vec3 fragWorldPos;
layout(location = 2) out vec3 fragNormal;
layout(location = 3) out vec2 fragTexCoord;
layout(location = 4) out float fragMetallic;
layout(location = 5) out float fragRoughness;

void main() {
    vec4 world_pos = pc.model * vec4(inPosition, 1.0);
    gl_Position = scene.proj * scene.view * world_pos;
    fragColor = pc.base_color;
    fragWorldPos = world_pos.xyz;
    fragNormal = normalize(mat3(pc.model) * inNormal);
    fragTexCoord = inTexCoord;
    fragMetallic = pc.metallic;
    fragRoughness = pc.roughness;
}
