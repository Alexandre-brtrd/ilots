cbuffer A : register(b1) {
    float2 uGrid; float uAspect; float uT;
    float uN; float uI; float uGlow; float uCols;
    float4 uC1_; float4 uC2_; float4 uC3_; float4 uTeinte;
    float2 uRes; float2 uDir; float uFirst; float3 vide_;
};
#define uC1 uC1_.rgb
#define uC2 uC2_.rgb
#define uC3 uC3_.rgb
struct E { float4 pos : SV_Position; float2 uv : TEXCOORD0; };
static float2 ici;
