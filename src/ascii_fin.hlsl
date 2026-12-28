Texture2D uA : register(t0);
Texture2D uB : register(t1);
Texture2D uG : register(t2);
SamplerState ech : register(s0);
float h(float2 p) { return frac(52.9829189 * frac(dot(p, float2(.06711056, .00583715)))); }
float4 flou(E e) : SV_Target {
    float2 uv = e.pos.xy / uGrid; float4 s = 0; float w = 0;
    [loop] for (int i = -6; i <= 6; i++) {
        float k = exp(-float(i * i) / 10.); float4 t = uA.SampleLevel(ech, uv + uDir * i / uGrid, 0);
        if (uFirst > .5) { float m = max(t.r, max(t.g, t.b)); t.rgb *= smoothstep(.12, .8, m); }
        s += t * k; w += k;
    }
    return s / w;
}
float4 fin(E e) : SV_Target {
    float2 uv = e.pos.xy / uRes, cp = uv * uGrid, c = floor(cp), f = cp - c;
    float4 s = uA.Load(int3(c, 0));
    float gi = floor(s.a * 32.);
    float m = uG.SampleLevel(ech, float2((gi + f.x) / uCols, f.y), 0).r;
    float3 col = s.rgb * m * 1.12 + s.rgb * .10 + uB.SampleLevel(ech, uv, 0).rgb * uGlow;
    float2 v = uv - .5; col *= 1. - .55 * dot(v, v);
    return float4(col + (h(e.pos.xy) - .5) / 255., 1);
}
