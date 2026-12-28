float3 lis(float2 uv) {
    uv = (uv - 0.5) * cad.xy + 0.5;
    if (reg.w > 0.5 && (uv.x < 0 || uv.x > 1 || uv.y < 0 || uv.y > 1)) return 0;
    return src.SampleLevel(ech, uv, 0).rgb;
}
float4 ps(V v) : SV_Target {
    float r = res.x / res.y;
    float2 p = float2(v.uv.x * r, v.uv.y), dec = 0;
    float eclat = 0;
    if (eff.y > 0) {
        for (int k = 0; k < 16; k++) {
            float4 g = gouttes[k];
            if (g.w <= 0) continue;
            float2 d = p - g.xy; float l = length(d) + 1e-4;
            // un anneau qui s'élargit et s'éteint
            float x = l - g.z * 0.42;
            float o = sin(x * 70) * exp(-x * x * 260) * exp(-g.z * 2.1) * g.w;
            dec += d / l * o * 0.011 * force; eclat += o * 0.10 * force;
        }
    }
    float2 uv = v.uv + float2(dec.x / r, dec.y);
    if (eff.x > 0) uv = (uv - 0.5) * (1 - 0.05 * force) + 0.5 + (souris.xy - 0.5) * 0.045 * force;
    float3 c;
    if (reg.z > 0) {
        float2 e = reg.z * 0.012 * float2(1 / r, 1); c = 0;
        for (int i = 0; i < 24; i++) { float a = i * 2.39996, q = sqrt((i + 0.5) / 24); c += lis(uv + float2(cos(a), sin(a)) * q * e); }
        c /= 24;
    } else c = lis(uv);
    c = lerp(dot(c, float3(0.2126, 0.7152, 0.0722)).xxx, c, reg.y) * reg.x;
    c += eclat * (0.25 + c);
    float2 m = float2(souris.x * r, souris.y);
    if (eff.z > 0) { float l = length(p - m); float h = exp(-l * l * 9) * souris.z; c = c * (1 - 0.35 * souris.z * force) + c * h * 1.3 * force + h * 0.05 * force; }
    if (eff.w > 0) {
        float h = 0;
        for (int j = 0; j < 15; j++) {
            float4 a = queue[j], b = queue[j + 1];
            if (b.z <= 0 || b.z > 0.9) continue;
            float2 ab = b.xy - a.xy; float q = saturate(dot(p - a.xy, ab) / (dot(ab, ab) + 1e-6));
            float l = length(p - a.xy - ab * q); float w = 0.0035 * (1 - b.z / 0.9) + 0.0004;
            h = max(h, (w * w / (l * l + w * w)) * (1 - b.z / 0.9));
        }
        c += h * force;
    }
    // un grain d'un demi-niveau : pas de bandes dans les dégradés sombres
    c += (hach(v.pos.xy) - 0.5) / 255;
    return float4(saturate(c), 1);
}
