cbuffer C : register(b0) {
    float2 res; float t; float force;
    float4 souris;      // xy : position 0-1 lissée, z : présence, w : zoom de la parallaxe
    float4 cad;         // xy : échelle de l'image, zw : 1 / taille de l'image
    float4 reg;         // lumière, saturation, flou, bandes noires
    float4 eff;         // parallaxe, ondes, halo, traînée
    float4 teinte;
    float4 gouttes[16]; // xy en hauteurs d'écran, z : âge, w : force
    float4 queue[16];   // xy en hauteurs d'écran, z : âge
};
Texture2D src : register(t0);
SamplerState ech : register(s0);
struct V { float4 pos : SV_Position; float2 uv : TEXCOORD0; };
V vs(uint i : SV_VertexID) { V o; o.uv = float2((i << 1) & 2, i & 2); o.pos = float4(o.uv * float2(2, -2) + float2(-1, 1), 0, 1); return o; }

float hach(float2 p) { p = frac(p * float2(123.34, 456.21)); p += dot(p, p + 45.32); return frac(p.x * p.y); }
float bruit(float2 p) {
    float2 i = floor(p), f = frac(p); f = f * f * (3 - 2 * f);
    return lerp(lerp(hach(i), hach(i + float2(1, 0)), f.x), lerp(hach(i + float2(0, 1)), hach(i + float2(1, 1)), f.x), f.y);
}
float nappe(float2 p) { float s = 0, a = 0.5; for (int k = 0; k < 4; k++) { s += a * bruit(p); p = float2(p.x * 1.6 - p.y * 1.2, p.x * 1.2 + p.y * 1.6) + 3.1; a *= 0.5; } return s; }
