// Draws one source as a textured rectangle on the canvas.
cbuffer Quad : register(b0) {
    float4 rect;   // x0, y0, x1, y1 in clip space
    float4 uv;     // u0, v0, u1, v1
    float4 color;  // solid color, or tint for text
    float opacity;
    uint mode;     // 0 opaque texture, 1 premultiplied texture, 2 solid, 3 NV12, 4 linear HDR, 5 finished canvas
    uint2 pad;
};
Texture2D tex0 : register(t0);
Texture2D tex1 : register(t1);
SamplerState samp : register(s0);

struct V { float4 pos : SV_Position; float2 uv : TEXCOORD; };

V vs(uint id : SV_VertexID) {
    float2 c = float2(id & 1, id >> 1);
    V o;
    o.pos = float4(lerp(rect.xy, rect.zw, c), 0, 1);
    o.uv = lerp(uv.xy, uv.zw, c);
    return o;
}

// Brings what is brighter than white back into range, and leaves everything else alone.
float3 tame(float3 c) {
    c = max(c, 0);
    float m = max(c.r, max(c.g, c.b));
    return m <= 1 ? c : lerp(c / m, 1, 0.6 * (1 - 1 / m));
}

// The usual curve for screens, going on above white.
float3 curve(float3 c) {
    float3 a = abs(c);
    return sign(c) * (a <= 0.0031308 ? a * 12.92 : 1.055 * pow(a, 1 / 2.4) - 0.055);
}

float4 ps(V i) : SV_Target {
    float4 c;
    if (mode == 2) {
        c = float4(color.rgb * color.a, color.a);
    } else if (mode == 3) {
        float y = (tex0.Sample(samp, i.uv).r - 16.0 / 255.0) * (255.0 / 219.0);
        float2 k = (tex1.Sample(samp, i.uv).rg - 128.0 / 255.0) * (255.0 / 224.0);
        c = float4(saturate(float3(y + 1.5748 * k.y, y - 0.1873 * k.x - 0.4681 * k.y, y + 1.8556 * k.x)), 1);
    } else {
        c = tex0.Sample(samp, i.uv);
        if (mode != 1) c.a = 1;
        if (mode == 4) {
            // `color` holds the brightness, and whether the canvas stops at white.
            c.rgb = curve(c.rgb * color.x);
            if (color.y > 0) c.rgb = tame(c.rgb);
        }
        if (mode == 5) c.rgb = tame(c.rgb);
    }
    return c * opacity;  // premultiplied output
}
