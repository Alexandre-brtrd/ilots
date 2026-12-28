//@encre
float3 fond(float2 uv, float2 p, float t, float2 m) {
    float2 d = p - m; float l = dot(d, d);
    p += d * 0.22 * exp(-l * 7) ;
    float2 q = float2(nappe(p * 1.6 + t * 0.05), nappe(p * 1.6 + 5.2 - t * 0.04));
    float2 r = float2(nappe(p * 1.6 + 3 * q + 1.7 + t * 0.07), nappe(p * 1.6 + 3 * q + 8.3 - t * 0.05));
    float f = nappe(p * 1.6 + 3 * r);
    float v = pow(saturate(f * 1.5 - 0.25), 2.2);
    return lerp(0.012, teinte.rgb, v * 0.85) + teinte.rgb * pow(saturate(r.x * 1.3 - 0.35), 4) * 0.5;
}
//@points
float3 fond(float2 uv, float2 p, float t, float2 m) {
    float n = 34; float2 g = p * n, i = floor(g) + 0.5;
    float2 c = i / n, d = c - m; float l = length(d);
    float o = sin(length(c - 0.4) * 14 - t * 1.1) * 0.5 + bruit(c * 3 + t * 0.15);
    float2 pousse = d / (l + 1e-3) * exp(-l * l * 28) * 0.42;
    float ray = 0.05 + 0.13 * saturate(o) + 0.13 * exp(-l * l * 40);
    float e = length(g - i - pousse);
    float v = smoothstep(ray + 0.05, ray - 0.05, e);
    return 0.010 + teinte.rgb * v * (0.16 + 0.55 * saturate(o) * 0.7 + exp(-l * l * 30));
}
//@caracteres
float signe(uint n, float2 p) {
    p = floor(p * float2(5, 5)); if (p.x < 0 || p.x > 4 || p.y < 0 || p.y > 4) return 0;
    uint b = (uint)(p.x + 0.5) + 5 * (uint)(p.y + 0.5); return (n >> b) & 1;
}
float3 fond(float2 uv, float2 p, float t, float2 m) {
    float n = 78; float2 g = p * float2(n * 1.35, n * 0.86), i = floor(g), f = frac(g);
    float2 c = i / float2(n * 1.35, n * 0.86), d = c - m; float l = length(d);
    float v = sin(c.x * 5 + c.y * 9 + sin(c.y * 11 + t * 0.35) * 1.6 + t * 0.25) * 0.5 + 0.5;
    v = v * 0.55 + nappe(c * 2.6 + t * 0.07) * 0.6 - 0.12;
    v += exp(-l * l * 34) * (0.45 + 0.2 * sin(l * 60 - t * 7));
    v = saturate(v);
    uint k = 4096; // . : * o & 8 @ #
    if (v > 0.18) k = 65600; if (v > 0.30) k = 332772; if (v > 0.42) k = 15255086; if (v > 0.55) k = 23385164; if (v > 0.66) k = 15252014; if (v > 0.78) k = 13199452; if (v > 0.88) k = 11512810;
    float s = signe(k, (f - 0.5) * 1.22 + 0.5);
    return 0.008 + teinte.rgb * s * (0.05 + v * v * 1.05);
}
//@etoiles
float3 fond(float2 uv, float2 p, float t, float2 m) {
    float3 c = lerp(float3(0.004, 0.005, 0.009), float3(0.018, 0.022, 0.035), uv.y);
    c += teinte.rgb * pow(nappe(p * 1.3 + t * 0.012), 3) * 0.16;
    for (int k = 1; k <= 4; k++) {
        float z = k; float2 q = p * (5 + 6 * (4 - z)) + (m - 0.5) * z * 0.55 + float2(t * 0.02 * z, z * 17.3);
        float2 i = floor(q), f = frac(q) - 0.5; float h = hach(i + z * 7.7);
        if (h > 0.62) {
            float2 o = (float2(hach(i + 1.3), hach(i + 4.1)) - 0.5) * 0.7; float l = length(f - o);
            float a = 0.55 + 0.45 * sin(t * (0.6 + 2.2 * hach(i + 9)) + h * 40);
            float w = 0.010 * z * (0.5 + hach(i + 2.2));
            c += teinte.rgb * a * (w * w / (l * l + w * w * 0.4)) * smoothstep(0.5, 0.1, l) * 0.5;
        }
    }
    return c;
}
//@relief
float3 fond(float2 uv, float2 p, float t, float2 m) {
    float2 d = p - m; float h = nappe(p * 1.7 + t * 0.03) + 0.28 * exp(-dot(d, d) * 16);
    float k = h * 15, w = fwidth(k) * 1.1, e = abs(frac(k) - 0.5);
    float li = smoothstep(0.5 - w * 1.3, 0.5, e);
    float gr = step(0.5, frac(floor(k + 0.5) / 5 + 0.01) < 0.19 ? 1 : 0);
    return 0.010 + teinte.rgb * (li * (0.20 + 0.6 * gr + 0.5 * exp(-dot(d, d) * 10)) + pow(saturate(h - 0.35), 2) * 0.16);
}
//@pluie
float signe(uint n, float2 p) {
    p = floor(p * float2(5, 5)); if (p.x < 0 || p.x > 4 || p.y < 0 || p.y > 4) return 0;
    uint b = (uint)(p.x + 0.5) + 5 * (uint)(p.y + 0.5); return (n >> b) & 1;
}
float3 fond(float2 uv, float2 p, float t, float2 m) {
    float2 n = float2(62, 44); float2 g = p * n, i = floor(g), f = frac(g);
    float2 c = (i + 0.5) / n, d = c - m; float l = length(d);
    float s = 0;
    for (int k = 0; k < 2; k++) {
        float h = hach(float2(i.x, 3.7 + k * 11)); float vit = 5 + 13 * h;
        float y = frac((i.y - t * vit) / (n.y * (1.1 + h)) + h * 7);
        s = max(s, pow(y, 7) * (k == 0 ? 1 : 0.45));
    }
    s = max(s, exp(-l * l * 60) * 0.55 * step(0.35, hach(i + floor(t * 9))));
    uint b = (uint)(hach(i + floor(t * (1 + 5 * hach(i.yx)))) * 33554431.0);
    float v = signe(b, (f - 0.5) * 1.35 + 0.5);
    return 0.006 + (teinte.rgb * s * 0.85 + pow(s, 18) * 0.6) * v;
}
