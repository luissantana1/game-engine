struct FragInput {
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
}

@group(0) @binding(0)
var fontTex: texture_2d<f32>;

@group(0) @binding(1)
var fontSamp: sampler;

@fragment
fn main(input: FragInput) -> @location(0) vec4<f32> {
    return input.color * textureSample(fontTex, fontSamp, input.uv);
}
