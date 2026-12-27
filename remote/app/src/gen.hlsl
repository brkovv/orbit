// Промежуточные кадры только по картинке. Способ и расчёты — из предложения Framegen к chiaki-ng (PR 904), AGPL-3.0; перенесено на HLSL.
cbuffer C : register(b0) { float2 inv; float scale; float cost; float2 bad; float t; int coarseOn; int radius; int subpix; int fromRgb; int pad; float2 src; float2 pad2; };
Texture2D X : register(t0); Texture2D Y : register(t1); Texture2D Z : register(t2);
SamplerState L : register(s0);
float4 vs(uint i : SV_VertexID) : SV_Position { float2 p = float2((i << 1) & 2, i & 2); return float4(p * float2(2, -2) + float2(-1, 1), 0, 1); }
float4 luma(float4 pos : SV_Position) : SV_Target {
    float3 c = X.SampleLevel(L, pos.xy * inv, 0).rgb;
    return fromRgb ? dot(c, float3(0.2126, 0.7152, 0.0722)) : c.r;
}
float match(float2 uv, float2 hv) {
    float s = 0;
    [loop] for (int i = 0; i < 25; i++) { float2 o = float2(i % 5 - 2, i / 5 - 2) * inv; s += abs(X.SampleLevel(L, uv - hv + o, 0).r - Y.SampleLevel(L, uv + hv + o, 0).r); }
    return s / 25.0;
}
void test(float2 uv, float2 v, float2 ref, float extra, inout float2 bv, inout float bc) {
    float2 hv = 0.5 * v * inv;
    extra += cost * length(v - ref) * scale;
    float2 lo = min(uv - hv, uv + hv), hi = max(uv - hv, uv + hv);
    if (any(lo < 0) || any(hi > 1)) extra += 0.05;
    if (extra >= bc) return; // уже хуже найденного: не тратим видеокарту
    float c = match(uv, hv) + extra;
    if (c < bc) { bc = c; bv = v; }
}
float4 flow(float4 pos : SV_Position) : SV_Target {
    float2 uv = pos.xy * inv, bv = 0, pred = 0;
    float zero = match(uv, 0);
    if (coarseOn) pred = Z.SampleLevel(L, uv, 0).xy / scale;
    float bc = zero + cost * length(pred) * scale;
    if (coarseOn) {
        test(uv, pred, pred, 0, bv, bc);
        [loop] for (int i = 0; i < 16; i++) {
            float s, c; sincos((i & 7) * 0.785398, s, c);
            float2 n = Z.SampleLevel(L, uv + float2(c, s) * (i < 8 ? 3.0 : 8.0) * inv, 0).xy / scale;
            test(uv, n, n, 0.002, bv, bc);
        }
    }
    float2 mid = bv;
    int w = radius * 2 + 1;
    [loop] for (int j = 0; j < w * w; j++) { int2 o = int2(j % w, j / w) - radius; if (any(o != 0)) test(uv, mid + o, pred, 0.001, bv, bc); }
    if (subpix) { float2 m = bv; [loop] for (int k = 0; k < 9; k++) if (k != 4) test(uv, m + 0.5 * float2(k % 3 - 1, k / 3 - 1), pred, 0, bv, bc); }
    return float4(bv * scale, bc, max(zero - bc, 0));
}
float4 median(float4 pos : SV_Position) : SV_Target {
    float4 s[9]; int best = 4; float bd = 1e20;
    int2 hi = int2(1.0 / inv + 0.5) - 1;
    [unroll] for (int i = 0; i < 9; i++) s[i] = X.Load(int3(clamp(int2(pos.xy) + int2(i % 3 - 1, i / 3 - 1), 0, hi), 0));
    [unroll] for (int a = 0; a < 9; a++) { float d = 0; [unroll] for (int b = 0; b < 9; b++) d += length(s[a].xy - s[b].xy); if (d < bd) { bd = d; best = a; } }
    return float4(s[best].xy, s[4].zw);
}
float4 copy(float4 pos : SV_Position) : SV_Target { return float4(X.Load(int3(pos.xy, 0)).rgb, 1); }
float4 warp(float4 pos : SV_Position) : SV_Target {
    float2 uv = pos.xy * inv;
    float4 f = Z.SampleLevel(L, uv, 0);
    float2 v = f.xy * src;
    float3 a = X.SampleLevel(L, uv - t * v, 0).rgb, b = Y.SampleLevel(L, uv + (1 - t) * v, 0).rgb;
    // у края предмета вектор мог достаться от соседа: пробуем движение рядом и берём то, при котором кадры сходятся
    float dl = dot(abs(a - b), 1.0 / 3.0);
    [branch] if (dl > 0.04) {
        float best = dl * 0.75;
        [loop] for (int i = 0; i < 12; i++) {
            float s, c; sincos(i * 1.047198 + (i < 6 ? 0 : 0.5236), s, c);
            float2 w = Z.SampleLevel(L, uv + float2(c, s) * (i < 6 ? 10.0 : 26.0) * src, 0).xy * src;
            float3 p = X.SampleLevel(L, uv - t * w, 0).rgb, q = Y.SampleLevel(L, uv + (1 - t) * w, 0).rgb;
            float e = dot(abs(p - q), 1.0 / 3.0);
            if (e < best) { best = e; a = p; b = q; }
        }
    }
    float3 r = lerp(a, b, t);
    // один из кадров закрыт другим предметом: берём ближний по времени
    float d = abs(dot(a - b, float3(0.2126, 0.7152, 0.0722)));
    r = lerp(r, t < 0.5 ? a : b, smoothstep(0.06, 0.20, d));
    // движение не нашлось (смена сцены, искры): показываем настоящий кадр
    float3 n = t < 0.5 ? X.SampleLevel(L, uv, 0).rgb : Y.SampleLevel(L, uv, 0).rgb;
    return float4(lerp(r, n, smoothstep(bad.x, bad.y, f.z)), 1);
}
