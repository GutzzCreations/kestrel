// Audio meter drawn straight from the live level, without running UI layout.
cbuffer Meter : register(b0) {
    float4 rect;    // clip space
    float4 low;
    float4 mid;
    float4 high;
    float4 track;
    float2 size;    // pixels
    float level;    // 0..1
    float peak;     // 0..1
};
struct V { float4 pos : SV_Position; float2 uv : TEXCOORD; };

V vs(uint id : SV_VertexID) {
    float2 c = float2(id & 1, id >> 1);
    V o;
    o.pos = float4(lerp(rect.xy, rect.zw, c), 0, 1);
    o.uv = c;
    return o;
}

float4 ps(V i) : SV_Target {
    float2 p = i.uv * size;
    float r = size.y * 0.5;
    float2 q = float2(max(abs(p.x - size.x * 0.5) - (size.x * 0.5 - r), 0), p.y - r);
    float mask = saturate(r - length(q) + 0.5);
    float3 zone = lerp(low.rgb, mid.rgb, smoothstep(0.55, 0.72, i.uv.x));
    zone = lerp(zone, high.rgb, smoothstep(0.82, 0.92, i.uv.x));
    float lit = saturate((level - i.uv.x) * size.x + 0.5);
    float tick = peak > 0.01 ? saturate(1.5 - abs(p.x - peak * size.x)) : 0;
    // Glossy tube: a bright upper half and a glow along the bottom.
    zone += i.uv.y < 0.5 ? 0.42 - 0.5 * i.uv.y : 0.3 * (i.uv.y - 0.5);
    float3 well = track.rgb * (0.86 + 0.14 * smoothstep(0, 0.6, i.uv.y));
    float3 c = saturate(lerp(well, zone, max(lit, tick)));
    return float4(c * mask, mask);
}
