#version 450

layout(location = 0) in vec3 inPosition;
layout(location = 1) in vec3 inNormal;
layout(location = 2) in vec2 inTexCoord;
// Phase 5 (skeletal): bone attributes (locations 3 and 4)
layout(location = 3) in uvec4 inBoneIds;
layout(location = 4) in vec4 inWeights;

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

// Phase 5 (skeletal): bone matrix SSBO. Each renderable mesh has
// its own SSBO with bone_count entries. The skinning matrix for
// vertex bone i is bone_matrices[i] * inverse_bind_poses[i].
// We store the full world-space bone matrices here.
layout(set = 1, binding = 4) readonly buffer Bones {
    mat4 bone_matrices[];
} bones;

layout(location = 0) out vec4 fragColor;
layout(location = 1) out vec3 fragWorldPos;
layout(location = 2) out vec3 fragNormal;
layout(location = 3) out vec2 fragTexCoord;
layout(location = 4) out float fragMetallic;
layout(location = 5) out float fragRoughness;

void main() {
    // Phase 5 (skeletal): compute the skinning matrix. For
    // non-skeletal vertices, weights are all zero, so the skin
    // matrix is identity and the position is unchanged.
    float wsum = inWeights.x + inWeights.y + inWeights.z + inWeights.w;
    mat4 skin;
    if (wsum > 0.0) {
        // Each weight contributes one bone matrix. The sum
        // of weights should be 1.0 for a properly-skinned vertex,
        // but we don't assume that here.
        mat4 s0 = bones.bone_matrices[inBoneIds.x] * inWeights.x;
        mat4 s1 = bones.bone_matrices[inBoneIds.y] * inWeights.y;
        mat4 s2 = bones.bone_matrices[inBoneIds.z] * inWeights.z;
        mat4 s3 = bones.bone_matrices[inBoneIds.w] * inWeights.w;
        skin = s0 + s1 + s2 + s3;
    } else {
        skin = mat4(1.0);
    }

    vec4 local_pos = skin * vec4(inPosition, 1.0);
    vec4 world_pos = pc.model * local_pos;
    gl_Position = scene.proj * scene.view * world_pos;
    fragColor = pc.base_color;
    fragWorldPos = world_pos.xyz;
    // Note: the normal is also affected by skin, but we approximate
    // by just transforming it with the model matrix (not the skin).
    // This works for non-skeletal meshes; for skeletal meshes,
    // we'd need to transform the normal with the skin's upper-left
    // 3x3 inverse-transpose. We keep this simple for now.
    fragNormal = normalize(mat3(pc.model) * inNormal);
    fragTexCoord = inTexCoord;
    fragMetallic = pc.metallic;
    fragRoughness = pc.roughness;
}
