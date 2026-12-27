// Очистка от шума и следов сжатия до увеличения: сглаживание внутри ровных мест и накопление по времени там, где картинка стоит.
cbuffer C : register(b0) { float2 inv; float force; float have; };
Texture2D T : register(t0); Texture2D H : register(t1);
SamplerState L : register(s0);
float4 vs(uint i : SV_VertexID) : SV_Position { float2 p = float2((i << 1) & 2, i & 2); return float4(p * float2(2, -2) + float2(-1, 1), 0, 1); }
static const float3 Y = float3(0.2126, 0.7152, 0.0722);
float4 clean(float4 pos : SV_Position) : SV_Target {
    float2 uv = pos.xy * inv;
    float3 c = T.SampleLevel(L, uv, 0).rgb;
    // соседи: среднее, разброс и прошлый очищенный кадр
    float3 m = 0, q = 0, old = 0;
    float3 n[9];
    [unroll] for (int i = 0; i < 9; i++) { float2 o = float2(i % 3 - 1, i / 3 - 1) * inv; n[i] = T.SampleLevel(L, uv + o, 0).rgb; m += n[i]; q += n[i] * n[i]; old += H.SampleLevel(L, uv + o, 0).rgb; }
    m /= 9; q = sqrt(max(q / 9 - m * m, 0)); old /= 9;
    // края и мелкие детали отличаются от центра сильнее шума и в среднее не попадают
    float s = 0.012 + 0.030 * force, k = 0.5 / (s * s);
    float3 a = c; float w = 1;
    [unroll] for (int j = 0; j < 9; j++) if (j != 4) { float3 d = n[j] - c; float x = exp(-dot(d * d, Y) * k) * 0.8; a += n[j] * x; w += x; }
    [unroll] for (int t = 0; t < 8; t++) { float si, co; sincos(t * 0.785398 + 0.39, si, co); float3 v = T.SampleLevel(L, uv + float2(co, si) * 2.3 * inv, 0).rgb; float3 d = v - c; float x = exp(-dot(d * d, Y) * k) * 0.55; a += v * x; w += x; }
    a = lerp(c, a / w, saturate(0.35 + 0.65 * force));
    // место не изменилось: берём прошлое, но не дальше, чем позволяют соседи (без шлейфов)
    float d = dot(abs(m - old), Y);
    float still = 1 - smoothstep(0.006, 0.006 + 0.016 * (0.5 + force), d);
    float3 h = H.SampleLevel(L, uv, 0).rgb, r = q * 1.2 + 0.004;
    h = clamp(h, m - r, m + r);
    return float4(lerp(a, h, still * have * (0.55 + 0.33 * force)), 1);
}
