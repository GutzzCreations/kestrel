// egui meshes: positions in points, sRGB-encoded premultiplied colors, blended in gamma space.
cbuffer Screen : register(b0) { float2 size; float2 pad; };
Texture2D tex0 : register(t0);
SamplerState samp : register(s0);

struct V { float4 pos : SV_Position; float2 uv : TEXCOORD; float4 color : COLOR; };

V vs(float2 pos : POSITION, float2 uv : TEXCOORD, float4 color : COLOR) {
    V o;
    o.pos = float4(pos.x / size.x * 2 - 1, 1 - pos.y / size.y * 2, 0, 1);
    o.uv = uv;
    o.color = color;
    return o;
}

float4 ps(V i) : SV_Target {
    float4 c = i.color * tex0.Sample(samp, i.uv);
    // Dither by under one level, so soft dark gradients do not show bands.
    float n = frac(52.9829189 * frac(dot(i.pos.xy, float2(0.06711056, 0.00583715))));
    c.rgb += (n - 0.5) / 255.0 * c.a;
    return c;
}
