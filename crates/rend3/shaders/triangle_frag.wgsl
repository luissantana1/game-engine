const PI: f32 = 3.14159265359;

@group(0) @binding(0)
var<uniform> scene: SceneUBO;

struct SceneUBO {
    view: mat4x4<f32>,
    proj: mat4x4<f32>,
    ambient: vec4<f32>,
    light_positions: array<vec4<f32>, 8>,
    light_colors: array<vec4<f32>, 8>,
    light_count: u32,
    shadow_enabled: u32,
    light_space: mat4x4<f32>,
}

@group(0) @binding(1)
var shadowTex: texture_2d<f32>;

@group(0) @binding(2)
var shadowSamp: sampler;

@group(0) @binding(3)
var baseColorTex: texture_2d<f32>;

fn fresnel_schlick(cos_theta: f32, F0: vec3<f32>) -> vec3<f32> {
    return F0 + (1.0 - F0) * pow(clamp(1.0 - cos_theta, 0.0, 1.0), 5.0);
}

fn distribution_ggx(N: vec3<f32>, H: vec3<f32>, roughness: f32) -> f32 {
    let a = roughness * roughness;
    let a2 = a * a;
    let NdotH = max(dot(N, H), 0.0);
    let NdotH2 = NdotH * NdotH;
    let num = a2;
    let denom = (NdotH2 * (a2 - 1.0) + 1.0);
    let denom2 = PI * denom * denom + 1e-7;
    return num / denom2;
}

fn geometry_schlick_ggx(NdotV: f32, roughness: f32) -> f32 {
    let r = roughness + 1.0;
    let k = (r * r) / 8.0;
    let num = NdotV;
    let denom = NdotV * (1.0 - k) + k;
    return num / denom;
}

fn geometry_smith(N: vec3<f32>, V: vec3<f32>, L: vec3<f32>, roughness: f32) -> f32 {
    let NdotV = max(dot(N, V), 0.0);
    let NdotL = max(dot(N, L), 0.0);
    let ggx2 = geometry_schlick_ggx(NdotV, roughness);
    let ggx1 = geometry_schlick_ggx(NdotL, roughness);
    return ggx1 * ggx2;
}

fn calc_shadow(world_pos: vec4<f32>) -> f32 {
    if (scene.shadow_enabled == 0u) {
        return 1.0;
    }

    let light_proj = scene.light_space * world_pos;
    var proj_coords = light_proj.xyz / light_proj.w;

    if (proj_coords.z > 1.0 || proj_coords.z < 0.0) {
        return 1.0;
    }

    proj_coords = proj_coords * 0.5 + 0.5;
    let current_depth = proj_coords.z;
    let bias = 0.005;

    let texel_size = 1.0 / vec2<f32>(textureDimensions(shadowTex));

    var shadow: f32 = 0.0;
    for (var x = -1; x <= 1; x++) {
        for (var y = -1; y <= 1; y++) {
            let offset = vec2<f32>(f32(x), f32(y)) * texel_size;
            let pcf_depth = textureSample(shadowTex, shadowSamp, proj_coords.xy + offset).r;
            if (current_depth - bias > pcf_depth) {
                shadow += 1.0;
            }
        }
    }
    return 1.0 - shadow / 9.0;
}

@fragment
fn main(
    @location(0) fragColor: vec4<f32>,
    @location(1) fragWorldPos: vec3<f32>,
    @location(2) fragNormal: vec3<f32>,
    @location(3) fragTexCoord: vec2<f32>,
    @location(4) fragMetallic: f32,
    @location(5) fragRoughness: f32,
) -> @location(0) vec4<f32> {
    let N = normalize(fragNormal);
    let V = normalize(-fragWorldPos + 1e-8);

    let texColor = textureSample(baseColorTex, shadowSamp, fragTexCoord);
    let baseColor = fragColor.rgb * texColor.rgb;

    let F0 = mix(vec3<f32>(0.04), baseColor, fragMetallic);

    var Lo = scene.ambient.rgb * baseColor;

    for (var i = 0u; i < scene.light_count; i++) {
        let light_pos = scene.light_positions[i].xyz;
        let light_col = scene.light_colors[i].xyz;

        let L = normalize(light_pos - fragWorldPos + 1e-8);
        let H = normalize(V + L);
        let distance = length(light_pos - fragWorldPos);
        let attenuation = 1.0 / (distance * distance + 0.0001);
        let radiance = light_col * attenuation;

        let NDF = distribution_ggx(N, H, fragRoughness);
        let G = geometry_smith(N, V, L, fragRoughness);
        let F_val = fresnel_schlick(max(dot(H, V), 0.0), F0);

        let kS = F_val;
        var kD = vec3<f32>(1.0) - kS;
        kD = kD * (1.0 - fragMetallic);

        let NdotL = max(dot(N, L), 0.0001);
        let numerator = NDF * G * F_val;
        let denominator = 4.0 * max(dot(N, V), 0.0001) * NdotL;
        let specular = numerator / denominator;

        let shadow = calc_shadow(vec4<f32>(fragWorldPos, 1.0));
        Lo = Lo + (kD * baseColor / PI + specular) * radiance * NdotL * shadow;
    }

    return vec4<f32>(Lo, texColor.a * fragColor.a);
}
