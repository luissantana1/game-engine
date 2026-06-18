#version 450

#define PI 3.14159265359
#define MAX_LIGHTS_PER_TILE 256u

layout(location = 0) in vec4 fragColor;
layout(location = 1) in vec3 fragWorldPos;
layout(location = 2) in vec3 fragNormal;
layout(location = 3) in vec2 fragTexCoord;
layout(location = 4) in float fragMetallic;
layout(location = 5) in float fragRoughness;

layout(location = 0) out vec4 outColor;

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

layout(binding = 1) sampler2D shadowMap;
layout(binding = 3) uniform sampler2D baseColorTex;

layout(std430, binding = 4) readonly buffer LightIndexBuffer {
    uint light_indices[];
} light_index_buffer;

layout(std430, binding = 5) readonly buffer LightCountBuffer {
    uint light_counts[];
} light_count_buffer;

vec3 fresnel_schlick(float cos_theta, vec3 F0) {
    return F0 + (1.0 - F0) * pow(clamp(1.0 - cos_theta, 0.0, 1.0), 5.0);
}

float distribution_ggx(vec3 N, vec3 H, float roughness) {
    float a = roughness * roughness;
    float a2 = a * a;
    float NdotH = max(dot(N, H), 0.0);
    float NdotH2 = NdotH * NdotH;
    float num = a2;
    float denom = (NdotH2 * (a2 - 1.0) + 1.0);
    denom = PI * denom * denom + 1e-7;
    return num / denom;
}

float geometry_schlick_ggx(float NdotV, float roughness) {
    float r = roughness + 1.0;
    float k = (r * r) / 8.0;
    float num = NdotV;
    float denom = NdotV * (1.0 - k) + k;
    return num / denom;
}

float geometry_smith(vec3 N, vec3 V, vec3 L, float roughness) {
    float NdotV = max(dot(N, V), 0.0);
    float NdotL = max(dot(N, L), 0.0);
    float ggx2 = geometry_schlick_ggx(NdotV, roughness);
    float ggx1 = geometry_schlick_ggx(NdotL, roughness);
    return ggx1 * ggx2;
}

float calc_shadow(vec4 world_pos) {
    if (scene.shadow_enabled == 0u) return 1.0;

    vec4 light_proj = scene.light_space * world_pos;
    vec3 proj_coords = light_proj.xyz / light_proj.w;

    if (proj_coords.z > 1.0 || proj_coords.z < 0.0) return 1.0;

    proj_coords = proj_coords * 0.5 + 0.5;
    float current_depth = proj_coords.z;
    float bias = 0.005;

    vec2 texel_size = 1.0 / textureSize(shadowMap, 0);
    float shadow = 0.0;
    for (int x = -1; x <= 1; x++) {
        for (int y = -1; y <= 1; y++) {
            float pcf_depth = texture(shadowMap, proj_coords.xy + vec2(x, y) * texel_size).r;
            shadow += current_depth - bias > pcf_depth ? 1.0 : 0.0;
        }
    }
    return 1.0 - shadow / 9.0;
}

void main() {
    vec3 N = normalize(fragNormal);
    vec3 V = normalize(-fragWorldPos + 1e-8);

    vec4 texColor = texture(baseColorTex, fragTexCoord);
    vec3 baseColor = fragColor.rgb * texColor.rgb;

    vec3 F0 = mix(vec3(0.04), baseColor, fragMetallic);

    vec3 Lo = scene.ambient.rgb * baseColor;

    uint tile_x = uint(gl_FragCoord.x) / scene.tile_size;
    uint tile_y = uint(gl_FragCoord.y) / scene.tile_size;
    uint tile_index = tile_y * scene.tiles_x + tile_x;
    uint light_count = light_count_buffer.light_counts[tile_index];
    uint base = tile_index * MAX_LIGHTS_PER_TILE;

    for (uint j = 0u; j < light_count; j++) {
        uint i = light_index_buffer.light_indices[base + j];

        vec3 light_pos = scene.light_positions[i].xyz;
        vec3 light_col = scene.light_colors[i].xyz;
        uint light_type = uint(scene.light_positions[i].w + 0.5);

        vec3 L;
        vec3 radiance;

        if (light_type == 0u) {
            // Directional: light_pos is the world-space position of the sun.
            // The direction toward the scene origin is normalize(-light_pos).
            L = normalize(-light_pos + 1e-8);
            radiance = light_col;
        } else {
            // Point or spot: attenuate by squared distance.
            L = normalize(light_pos - fragWorldPos + 1e-8);
            float distance = length(light_pos - fragWorldPos);
            float attenuation = 1.0 / (distance * distance + 0.0001);
            radiance = light_col * attenuation;

            if (light_type == 2u) {
                // Spot: cos_inner is packed in light_colors[i].w as cos_inner + 100.0.
                float cos_inner = scene.light_colors[i].w - 100.0;
                float cos_outer = max(cos_inner - 0.1, 0.0);
                vec3 spot_dir = vec3(0.0, -1.0, 0.0);
                float cos_angle = dot(-L, spot_dir);
                float spot_factor = smoothstep(cos_outer, cos_inner, cos_angle);
                radiance *= spot_factor;
            }
        }

        vec3 H = normalize(V + L);
        float NDF = distribution_ggx(N, H, fragRoughness);
        float G = geometry_smith(N, V, L, fragRoughness);
        vec3 F = fresnel_schlick(max(dot(H, V), 0.0), F0);

        vec3 kS = F;
        vec3 kD = vec3(1.0) - kS;
        kD *= 1.0 - fragMetallic;

        float NdotL = max(dot(N, L), 0.0001);
        vec3 numerator = NDF * G * F;
        float denominator = 4.0 * max(dot(N, V), 0.0001) * NdotL;
        vec3 specular = numerator / denominator;

        float shadow = calc_shadow(vec4(fragWorldPos, 1.0));
        Lo += (kD * baseColor / PI + specular) * radiance * NdotL * shadow;
    }

    outColor = vec4(Lo, fragColor.a);
}
