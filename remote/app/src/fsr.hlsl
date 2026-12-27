// Copyright (c) 2021 Advanced Micro Devices, Inc. All rights reserved.
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in
// all copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.  IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
// THE SOFTWARE.

// FidelityFX FSR 1.0.2 (EASU + RCAS), AMD, лицензия MIT. Перенесено на HLSL для Orbit Play.
cbuffer C : register(b0) { float2 src; float2 dst; float2 at; float sharp; float pad; };
Texture2D T : register(t0);
float4 vs(uint i : SV_VertexID) : SV_Position { float2 p = float2((i << 1) & 2, i & 2); return float4(p * float2(2, -2) + float2(-1, 1), 0, 1); }
float3 tap(int2 p) { return T.Load(int3(clamp(p, int2(0, 0), int2(src) - 1), 0)).rgb; }
float lum(float3 c) { return c.b * 0.5 + (c.r * 0.5 + c.g); }
float rcpLo(float a) { return asfloat(0x7ef07ebb - asuint(a)); }
float rsqLo(float a) { return asfloat(0x5f347d74 - (asuint(a) >> 1)); }
float rcpMed(float a) { float b = asfloat(0x7ef19fff - asuint(a)); return b * (-b * a + 2.0); }
void put(inout float3 aC, inout float aW, float2 off, float2 dir, float2 len, float lob, float clp, float3 c) {
    float2 v = float2(off.x * dir.x + off.y * dir.y, off.x * -dir.y + off.y * dir.x) * len;
    float d2 = min(dot(v, v), clp);
    float wB = 0.4 * d2 - 1.0, wA = lob * d2 - 1.0;
    wB *= wB; wA *= wA;
    wB = 25.0 / 16.0 * wB - (25.0 / 16.0 - 1.0);
    float w = wB * wA;
    aC += c * w; aW += w;
}
void edge(inout float2 dir, inout float len, float w, float lA, float lB, float lC, float lD, float lE) {
    float dc = lD - lC, cb = lC - lB;
    float lenX = rcpLo(max(abs(dc), abs(cb)));
    float dirX = lD - lB;
    lenX = saturate(abs(dirX) * lenX); lenX *= lenX;
    float ec = lE - lC, ca = lC - lA;
    float lenY = rcpLo(max(abs(ec), abs(ca)));
    float dirY = lE - lA;
    lenY = saturate(abs(dirY) * lenY); lenY *= lenY;
    dir += float2(dirX, dirY) * w; len += (lenX + lenY) * w;
}
float4 easu(float4 pos : SV_Position) : SV_Target {
    float2 pp = (pos.xy - at) * src / dst - 0.5;
    float2 fp = floor(pp); pp -= fp;
    int2 f0 = int2(fp);
    float3 b = tap(f0 + int2(0, -1)), c = tap(f0 + int2(1, -1)), e = tap(f0 + int2(-1, 0)), f = tap(f0), g = tap(f0 + int2(1, 0)), h = tap(f0 + int2(2, 0));
    float3 i = tap(f0 + int2(-1, 1)), j = tap(f0 + int2(0, 1)), k = tap(f0 + int2(1, 1)), l = tap(f0 + int2(2, 1)), n = tap(f0 + int2(0, 2)), o = tap(f0 + int2(1, 2));
    float bL = lum(b), cL = lum(c), eL = lum(e), fL = lum(f), gL = lum(g), hL = lum(h), iL = lum(i), jL = lum(j), kL = lum(k), lL = lum(l), nL = lum(n), oL = lum(o);
    float2 dir = 0; float len = 0;
    edge(dir, len, (1 - pp.x) * (1 - pp.y), bL, eL, fL, gL, jL);
    edge(dir, len, pp.x * (1 - pp.y), cL, fL, gL, hL, kL);
    edge(dir, len, (1 - pp.x) * pp.y, fL, iL, jL, kL, nL);
    edge(dir, len, pp.x * pp.y, gL, jL, kL, lL, oL);
    float dirR = dot(dir, dir);
    bool zro = dirR < 1.0 / 32768.0;
    dirR = zro ? 1.0 : rsqLo(dirR);
    dir.x = zro ? 1.0 : dir.x;
    dir *= dirR;
    len *= 0.5; len *= len;
    float stretch = dot(dir, dir) * rcpLo(max(abs(dir.x), abs(dir.y)));
    float2 len2 = float2(1 + (stretch - 1) * len, 1 - 0.5 * len);
    float lob = 0.5 + ((1.0 / 4.0 - 0.04) - 0.5) * len;
    float clp = rcpLo(lob);
    float3 aC = 0; float aW = 0;
    put(aC, aW, float2(0, -1) - pp, dir, len2, lob, clp, b); put(aC, aW, float2(1, -1) - pp, dir, len2, lob, clp, c);
    put(aC, aW, float2(-1, 1) - pp, dir, len2, lob, clp, i); put(aC, aW, float2(0, 1) - pp, dir, len2, lob, clp, j);
    put(aC, aW, float2(0, 0) - pp, dir, len2, lob, clp, f); put(aC, aW, float2(-1, 0) - pp, dir, len2, lob, clp, e);
    put(aC, aW, float2(1, 1) - pp, dir, len2, lob, clp, k); put(aC, aW, float2(2, 1) - pp, dir, len2, lob, clp, l);
    put(aC, aW, float2(2, 0) - pp, dir, len2, lob, clp, h); put(aC, aW, float2(1, 0) - pp, dir, len2, lob, clp, g);
    put(aC, aW, float2(1, 2) - pp, dir, len2, lob, clp, o); put(aC, aW, float2(0, 2) - pp, dir, len2, lob, clp, n);
    float3 lo = min(min(f, g), min(j, k)), hi = max(max(f, g), max(j, k));
    return float4(saturate(clamp(aC / aW, lo, hi)), 1);
}
float4 rcas(float4 pos : SV_Position) : SV_Target {
    int2 p = int2(pos.xy - at);
    float3 b = tap(p + int2(0, -1)), d = tap(p + int2(-1, 0)), e = tap(p), f = tap(p + int2(1, 0)), h = tap(p + int2(0, 1));
    float bL = lum(b), dL = lum(d), eL = lum(e), fL = lum(f), hL = lum(h);
    float nz = 0.25 * (bL + dL + fL + hL) - eL;
    nz = saturate(abs(nz) * rcpMed(max(max(max(bL, dL), max(eL, fL)), hL) - min(min(min(bL, dL), min(eL, fL)), hL)));
    nz = 1 - 0.5 * nz;
    float3 mn = min(min(b, d), min(f, h)), mx = max(max(b, d), max(f, h));
    float3 hitMin = min(mn, e) / max(4 * mx, 1e-5), hitMax = (1 - max(mx, e)) / min(4 * mn - 4, -1e-5);
    float3 lobes = max(-hitMin, hitMax);
    float lobe = max(-(0.25 - 1.0 / 16.0), min(max(lobes.r, max(lobes.g, lobes.b)), 0)) * sharp * nz;
    return float4(saturate((lobe * (b + d + f + h) + e) * rcpMed(4 * lobe + 1)), 1);
}
