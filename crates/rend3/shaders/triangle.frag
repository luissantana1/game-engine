#version 450

layout(location = 0) in vec2 fragTexCoord;

layout(binding = 0) uniform texture2D uTex;
layout(binding = 1) uniform sampler uSampler;

layout(location = 0) out vec4 outColor;

void main() {
    outColor = texture(sampler2D(uTex, uSampler), fragTexCoord);
}
