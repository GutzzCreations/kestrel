// Turns the canvas into the recorded picture: scaling when sizes differ, then conversion to NV12,
// or P010 for HDR, with one pass per plane.
cbuffer Convert : register(b0) {
    float4 luma;    // weights of red, green and blue, and the largest value a pixel can have
    float4 range;   // black level, brightness range, color range, 1 to scale sideways or 0 for down
    float2 source;  // pixels
    float2 target;
    uint filter;    // 0 bilinear, 1 area, 2 bicubic, 3 lanczos
    float center;   // the number that stands for no color
    float unit;     // the number the texture calls 1
    uint pad;
    float4 light;   // brightness of white and of the peak in nits, 1 PQ or 2 HLG or 0 for plain
};
Texture2D tex0 : register(t0);
SamplerState samp : register(s0);

struct V { float4 pos : SV_Position; float2 uv : TEXCOORD; };

V vs(uint id : SV_VertexID) {
    float2 c = float2(id & 1, id >> 1);
    V o;
    o.pos = float4(c.x * 2 - 1, 1 - c.y * 2, 0, 1);
    o.uv = c;
    return o;
}

float brightness(float3 c) {
    return (range.x + range.y * dot(c, luma.rgb)) / unit;
}

float2 color(float3 c) {
    float y = dot(c, luma.rgb);
    return (center + range.z * 0.5 * float2((c.b - y) / (1 - luma.b), (c.r - y) / (1 - luma.r))) / unit;
}

float ps_y(V i) : SV_Target {
    return brightness(tex0.Sample(samp, i.uv).rgb);
}

float2 ps_uv(V i) : SV_Target {
    return color(tex0.Sample(samp, i.uv).rgb);
}

// The same from a canvas that goes above white.
float3 bright(float2 uv) {
    float3 c = tex0.Sample(samp, uv).rgb;
    if (light.z == 0) {
        // For viewers without HDR. The same as `tame` in quad.hlsl.
        c = max(c, 0);
        float m = max(c.r, max(c.g, c.b));
        return m <= 1 ? c : lerp(c / m, 1, 0.6 * (1 - 1 / m));
    }
    float3 a = abs(c);
    c = sign(c) * (a <= 0.04045 ? a / 12.92 : pow(abs(a + 0.055) / 1.055, 2.4));
    // From the colors of ordinary screens to the wide ones, in nits.
    c = float3(dot(c, float3(0.627404, 0.329283, 0.043313)), dot(c, float3(0.069097, 0.919540, 0.011362)),
               dot(c, float3(0.016391, 0.088013, 0.895595)));
    c = max(c, 0) * light.x;
    float m = max(c.r, max(c.g, c.b));
    if (m > light.y) c *= light.y / m;
    if (light.z == 1) {
        float3 y = pow(abs(c) / 10000, 0.1593017578125);
        return pow(abs((0.8359375 + 18.8515625 * y) / (1 + 18.6875 * y)), 78.84375);
    }
    // HLG describes the scene, so the screen's own boost comes off first.
    float gamma = 1.2 + 0.42 * log10(light.y / 1000);
    c /= light.y;
    c *= pow(max(dot(c, float3(0.2627, 0.6780, 0.0593)), 1e-6), (1 - gamma) / gamma);
    return c <= 1.0 / 12 ? sqrt(3 * abs(c)) : 0.17883277 * log(max(12 * c - 0.28466892, 1e-6)) + 0.55991073;
}

float ps_y_hdr(V i) : SV_Target {
    return brightness(bright(i.uv));
}

float2 ps_uv_hdr(V i) : SV_Target {
    return color(bright(i.uv));
}

float sinc(float x) {
    x *= 3.14159265;
    return abs(x) < 1e-4 ? 1 : sin(x) / x;
}

float weight(float x) {
    x = abs(x);
    if (filter == 1) return saturate(1 - x);
    if (filter == 3) return x < 3 ? sinc(x) * sinc(x / 3) : 0;
    // Catmull-Rom
    return x < 1 ? (1.5 * x - 2.5) * x * x + 1 : x < 2 ? ((-0.5 * x + 2.5) * x - 4) * x + 2 : 0;
}

// One direction of a separable resize. The kernel grows with the reduction, so no detail aliases.
float4 ps_scale(V i) : SV_Target {
    bool sideways = range.w > 0.5;
    float from = sideways ? source.x : source.y;
    float grow = max(from / (sideways ? target.x : target.y), 1);
    float center = (sideways ? i.uv.x : i.uv.y) * from;
    float reach = grow * (filter == 1 ? 0.5 : filter == 3 ? 3 : 2);
    int first = (int)floor(center - reach);
    int count = min((int)ceil(center + reach) - first, 64);
    int other = (int)(sideways ? i.pos.y : i.pos.x);
    float4 sum = 0;
    float total = 0;
    [loop] for (int n = 0; n < count; n++) {
        int at = first + n;
        float w;
        if (filter == 1) {
            // How much of this pixel lies under the new one.
            w = max(min(at + 1, center + reach) - max((float)at, center - reach), 0);
        } else {
            w = weight((at + 0.5 - center) / grow);
        }
        int p = clamp(at, 0, (int)from - 1);
        sum += w * tex0.Load(sideways ? int3(p, other, 0) : int3(other, p, 0));
        total += w;
    }
    // Sharp filters overshoot. Below black is left alone where it stands for a vivid color.
    return clamp(sum / total, luma.w > 1 ? -luma.w : 0, luma.w);
}
