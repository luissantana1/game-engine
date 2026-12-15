#version 450
// N64-style character, fragment stage. Matches scripts/contact_sheet.py.
// Render target: an *_SRGB swapchain/attachment (colours here are linear).
// Textures: upload as R8G8B8A8_SRGB so sampling returns linear values.
layout(location = 0) in vec4  vColor;
layout(location = 1) in vec2  vUV;
layout(location = 2) in float vLight;

layout(set = 2, binding = 0) uniform texture2D tex; // decal_* or tile_* texture (bind a 1x1 white texture otherwise)
layout(set = 2, binding = 1) uniform sampler samp;  // decal: LINEAR + CLAMP_TO_EDGE, tile: LINEAR + REPEAT,
                                                    // NEAREST (same wrap) when the 3-point filter flag is on

layout(push_constant) uniform Push {
    mat4 model;
    uint blendMode; // 0 = vertex colour, 1 = decal over vertex colour, 2 = multiply
    uint flags;     // bit 0: N64 3-point filter
} pc;

layout(location = 0) out vec4 outColor;

// The N64's 3-point bilinear filter: blends 3 texels instead of 4, which gives
// its characteristic wobbly blur. Use with a NEAREST sampler.
vec4 sampleN64(vec2 uv) {
    vec2 size = vec2(textureSize(sampler2D(tex, samp), 0));
    vec2 p = uv * size - 0.5;
    vec2 f = fract(p);
    vec2 base = (floor(p) + 0.5) / size;
    vec2 dx = vec2(1.0 / size.x, 0.0);
    vec2 dy = vec2(0.0, 1.0 / size.y);
    vec4 c00 = texture(sampler2D(tex, samp), base);
    vec4 c10 = texture(sampler2D(tex, samp), base + dx);
    vec4 c01 = texture(sampler2D(tex, samp), base + dy);
    vec4 c11 = texture(sampler2D(tex, samp), base + dx + dy);
    if (f.x + f.y < 1.0) {
        return c00 + f.x * (c10 - c00) + f.y * (c01 - c00);
    }
    return c11 + (1.0 - f.x) * (c01 - c11) + (1.0 - f.y) * (c10 - c11);
}

void main() {
    vec3 c = vColor.rgb;
    if (pc.blendMode != 0u) {
        vec4 t = ((pc.flags & 1u) != 0u) ? sampleN64(vUV) : texture(sampler2D(tex, samp), vUV);
        if (pc.blendMode == 1u) {
            c = mix(c, t.rgb, t.a);  // decal: face, emblems (alpha 0 shows the vertex colour)
        } else {
            c = c * t.rgb;           // tiled cloth: plaid, denim (vertex colour is white + baked shading)
        }
    }
    outColor = vec4(c * vLight, 1.0);
}
