//! Dessin Direct3D : shaders, textures, et ce qui part vers l'écran.
use super::source::*;
use super::biblio::*;
use crate::socle::{fichiers::*, formats::*};
use crate::systeme::{image::*, processus::*};
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D::Fxc::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;
use windows::core::*;

// ---- moteur ----
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Cste {
    pub res: [f32; 2], pub t: f32, pub force: f32, pub souris: [f32; 4], pub cad: [f32; 4], pub reg: [f32; 4], pub eff: [f32; 4],
    pub teinte: [f32; 4], pub gouttes: [[f32; 4]; 16], pub queue: [[f32; 4]; 16]
}
/// Fond ASCII d'un écran : la scène à un point par caractère, deux passes de halo, et les glyphes à la taille exacte.
pub struct Grille { pub sim: Tex, pub a: Tex, pub b: Tex, pub glyphes: Tex, pub w: u32, pub h: u32, pub taille: f32, pub fait: [f32; 3] }
#[derive(Default)]
pub struct Tampon { pub scene: Option<Tex>, pub grille: Option<Grille> }
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CsteA {
    pub grid: [f32; 2], pub aspect: f32, pub t: f32, pub n: f32, pub i: f32, pub halo: f32, pub cols: f32, pub c: [[f32; 4]; 3], pub teinte: [f32; 4],
    pub res: [f32; 2], pub dir: [f32; 2], pub premier: f32, pub vide: [f32; 3]
}
pub struct Tex { pub srv: ID3D11ShaderResourceView, pub tex: ID3D11Texture2D, pub w: u32, pub h: u32, pub cible: std::cell::OnceCell<ID3D11RenderTargetView> }
pub struct Moteur {
    pub d: ID3D11Device, pub c: ID3D11DeviceContext, pub vs: ID3D11VertexShader, pub fin: ID3D11PixelShader, pub cb: ID3D11Buffer,
    pub cba: ID3D11Buffer, pub flou: ID3D11PixelShader, pub ecrit: ID3D11PixelShader, pub ech: ID3D11SamplerState,
    pub mgr: Option<IMFDXGIDeviceManager>, pub wic: IWICImagingFactory,
    /// Ouvrir les vidéos sans leur son.
    pub muet: bool, pub ascii_s: u32,
    /// Plus grand écran, en pixels.
    pub ecran: (u32, u32),
    /// Vidéos qui se figent avec la carte graphique : décodées par le processeur.
    pub sans_carte: Vec<String>, pub gels: Vec<(String, Instant)>, pub files: Vec<(String, std::sync::Arc<std::sync::Mutex<Vec<(u32, u32)>>>)>,
}
/// Compilation gardée sur le disque : les grosses scènes demandent quelques secondes la première fois.
pub unsafe fn compile_garde(code: &str, entree: PCSTR, cible: PCSTR) -> std::result::Result<Vec<u8>, String> {
    let d = dossier().join("cache");
    let _ = std::fs::create_dir_all(&d);
    let f = d.join(format!("{:016x}.cso", graine_px(code.as_bytes())));
    if let Ok(b) = std::fs::read(&f) { if b.starts_with(b"DXBC") { return Ok(b); } }
    // sans la rigueur demandée ici, le compilateur arrondit et les enseignes du « Néon » changent de couleur
    let b = compile(code, entree, cible, D3DCOMPILE_OPTIMIZATION_LEVEL1 | D3DCOMPILE_IEEE_STRICTNESS)?;
    ecrit_atomique(&f, &b);
    Ok(b)
}
pub unsafe fn compile(code: &str, entree: PCSTR, cible: PCSTR, niveau: u32) -> std::result::Result<Vec<u8>, String> {
    let (mut o, mut e) = (None, None);
    let r = D3DCompile(code.as_ptr() as _, code.len(), None, None, None, entree, cible, niveau, 0, &mut o, Some(&mut e));
    if let (Ok(()), Some(b)) = (&r, &o) { return Ok(std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()).to_vec()); }
    Err(e.map(|b| String::from_utf8_lossy(std::slice::from_raw_parts(
        b.GetBufferPointer() as *const u8, b.GetBufferSize()
    )).trim_end_matches('\0').trim().to_string()).unwrap_or_else(|| format!("{r:?}")))
}
pub const BASE: &str = include_str!("../fond.hlsl");
/// Habillage d'un fond écrit en HLSL : il ne fournit que `float3 fond(uv, p, t, m)`.
pub fn habille(corps: &str) -> String {
    format!("{BASE}\n#line 1\n{corps}\nfloat4 ps(V v) : SV_Target {{ float r = res.x / res.y; return float4(max(fond(v.uv, float2(v.uv.x * r, v.uv.y), t, float2(souris.x * r, souris.y)), 0) + (hach(v.pos.xy) - 0.5) / 255, 1); }}")
}
pub fn code_scene(n: &str) -> Option<&'static str> { morceau(include_str!("../fond_scenes.hlsl"), n) }
pub const ASCII_BASE: &str = include_str!("../ascii_base.hlsl");
pub fn code_ascii(n: &str) -> Option<String> {
    let s = include_str!("../ascii.hlsl");
    Some(format!("{ASCII_BASE}\n{}\n{}\nfloat4 ps(E e) : SV_Target {{ ici = e.pos.xy; o = 0; dessin(); return o; }}", morceau(s, "commun")?, morceau(s, n)?))
}
pub static GLYPHES: &[u8] = include_bytes!("../glyphes.a8");
pub const NB_GLYPHES: usize = 28;
pub fn morceau(s: &'static str, n: &str) -> Option<&'static str> {
    let a = s.find(&format!("//@{n}\n"))? + n.len() + 4;
    let f = s[a..].find("//@").map(|x| a + x).unwrap_or(s.len());
    Some(&s[a..f])
}
/// Portable à deux cartes graphiques : la plus sobre suffit, et l'autre peut rester endormie.
pub unsafe fn econome() -> Option<IDXGIAdapter> {
    alimentation()?.batterie.then_some(())?;
    let f: IDXGIFactory6 = CreateDXGIFactory1().ok()?;
    let a: IDXGIAdapter1 = f.EnumAdapterByGpuPreference(0, DXGI_GPU_PREFERENCE_MINIMUM_POWER).ok()?;
    let d = a.GetDesc1().ok()?;
    if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 { return None; }
    journal(&format!("fonds animés : carte graphique « {} »", wz(&d.Description)));
    a.cast().ok()
}
impl Moteur {
    pub unsafe fn new() -> Result<Moteur> {
        let _ = MFStartup(MF_VERSION, MFSTARTUP_FULL);
        let (mut d, mut c) = (None, None);
        let nv = [D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_10_0];
        let eco = econome();
        let essaie = |t, f, d: &mut Option<ID3D11Device>, c: &mut Option<ID3D11DeviceContext>| D3D11CreateDevice(
            if t == D3D_DRIVER_TYPE_UNKNOWN { eco.as_ref() } else { None }, t, HMODULE::default(), f, Some(&nv), D3D11_SDK_VERSION, Some(d), None,
            Some(c)
        );
        if eco.is_some() { let _ = essaie(D3D_DRIVER_TYPE_UNKNOWN, D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT, &mut d, &mut c); }
        if d.is_none() { essaie(D3D_DRIVER_TYPE_HARDWARE, D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT, &mut d, &mut c)
            .or_else(|_| essaie(D3D_DRIVER_TYPE_HARDWARE, D3D11_CREATE_DEVICE_BGRA_SUPPORT, &mut d, &mut c)).or_else(|_| essaie(D3D_DRIVER_TYPE_WARP, D3D11_CREATE_DEVICE_BGRA_SUPPORT, &mut d, &mut c))?; }
        let (d, c) = (d.unwrap(), c.unwrap());
        // Media Foundation décode depuis ses propres fils : sans cette protection, les vidéos se figent.
        // L'interface de Direct3D 10 se demande à la carte, celle de Direct3D 11 au contexte.
        let a = d.cast::<windows::Win32::Graphics::Direct3D10::ID3D10Multithread>().map(|m| { let _ = m.SetMultithreadProtected(true); }).is_ok();
        let b = c.cast::<ID3D11Multithread>().map(|m| { let _ = m.SetMultithreadProtected(true); }).is_ok();
        if !a && !b { journal("fonds animés : protection entre fils indisponible"); }
        if let Ok(x) = d.cast::<IDXGIDevice1>() { let _ = x.SetMaximumFrameLatency(1); }
        // après un blocage, les vidéos se décodent sans la carte graphique
        let mgr = if std::env::var_os("ILOTS_SANS_CARTE").is_some() { None } else {
            (|| -> Result<IMFDXGIDeviceManager> {
                let (mut j, mut m) = (0, None);
                MFCreateDXGIDeviceManager(&mut j, &mut m)?;
                let m = m.ok_or_else(Error::empty)?;
                m.ResetDevice(&d, j)?;
                Ok(m)
            })().ok()
        };
        let err = |e: String| Error::new(E_FAIL, e);
        let v = compile(BASE, s!("vs"), s!("vs_4_0"), D3DCOMPILE_OPTIMIZATION_LEVEL3).map_err(err)?;
        let f = compile(&format!("{BASE}\n{}", include_str!("../fond_final.hlsl")), s!("ps"), s!("ps_4_0"), D3DCOMPILE_OPTIMIZATION_LEVEL3).map_err(err)?;
        let fa = format!("{ASCII_BASE}\n{}", include_str!("../ascii_fin.hlsl"));
        let (mut flou, mut ecrit, mut cba) = (None, None, None);
        d.CreatePixelShader(&compile(&fa, s!("flou"), s!("ps_4_0"), D3DCOMPILE_OPTIMIZATION_LEVEL3).map_err(err)?, None, Some(&mut flou))?;
        d.CreatePixelShader(&compile(&fa, s!("fin"), s!("ps_4_0"), D3DCOMPILE_OPTIMIZATION_LEVEL3).map_err(err)?, None, Some(&mut ecrit))?;
        d.CreateBuffer(
            &D3D11_BUFFER_DESC {
                ByteWidth: std::mem::size_of::<CsteA>() as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                ..Default::default()
            },
            None, Some(&mut cba)
        )?;
        let (mut vs, mut fin, mut cb, mut ech) = (None, None, None, None);
        d.CreateVertexShader(&v, None, Some(&mut vs))?;
        d.CreatePixelShader(&f, None, Some(&mut fin))?;
        d.CreateBuffer(
            &D3D11_BUFFER_DESC {
                ByteWidth: std::mem::size_of::<Cste>() as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                ..Default::default()
            },
            None, Some(&mut cb)
        )?;
        d.CreateSamplerState(
            &D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR, AddressU: D3D11_TEXTURE_ADDRESS_CLAMP, AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP, MaxLOD: f32::MAX, ..Default::default()
            },
            Some(&mut ech)
        )?;
        Ok(Moteur {
            vs: vs.unwrap(), fin: fin.unwrap(), cb: cb.unwrap(), cba: cba.unwrap(), flou: flou.unwrap(), ecrit: ecrit.unwrap(), ech: ech.unwrap(),
            mgr, wic: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?, d, c, muet: true, ascii_s: 60, ecran: (3840, 2160),
            sans_carte: vec![], gels: vec![], files: vec![]
        })
    }
    pub unsafe fn texture(&self, w: u32, h: u32, px: Option<&[u8]>) -> Result<Tex> {
        let de = D3D11_TEXTURE2D_DESC {
            Width: w, Height: h, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32, ..Default::default()
        };
        let (mut t, mut s) = (None, None);
        let i = px.map(|p| D3D11_SUBRESOURCE_DATA { pSysMem: p.as_ptr() as _, SysMemPitch: w * 4, SysMemSlicePitch: 0 });
        self.d.CreateTexture2D(&de, i.as_ref().map(|i| i as *const _), Some(&mut t))?;
        let t = t.unwrap();
        self.d.CreateShaderResourceView(&t, None, Some(&mut s))?;
        Ok(Tex { srv: s.unwrap(), tex: t, w, h, cible: Default::default() })
    }
    pub unsafe fn passe(&self, cible: &ID3D11RenderTargetView, w: u32, h: u32, ps: &ID3D11PixelShader, srv: &[&ID3D11ShaderResourceView], k: &Cste) {
        self.c.UpdateSubresource(&self.cb, 0, None, k as *const _ as _, 0, 0);
        self.c.PSSetShaderResources(0, Some(&[None, None, None]));
        self.c.OMSetRenderTargets(Some(&[Some(cible.clone())]), None);
        self.c.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: w as f32, Height: h as f32, MaxDepth: 1.0, ..Default::default() }]));
        self.c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        self.c.VSSetShader(&self.vs, None);
        self.c.PSSetShader(ps, None);
        self.c.PSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
        self.c.PSSetSamplers(0, Some(&[Some(self.ech.clone())]));
        if !srv.is_empty() { let v: Vec<_> = srv.iter().map(|s| Some((*s).clone())).collect(); self.c.PSSetShaderResources(0, Some(&v)); }
        self.c.Draw(3, 0);
    }
    /// Les glyphes réduits à la taille d'une case, par moyenne : nets et sans bavure.
    pub unsafe fn glyphes(&self, cw: f32, ch: f32) -> Result<Tex> {
        let (sw, sh) = (40usize, 60usize);
        let (w, h) = ((cw.round() as usize).max(1), (ch.round() as usize).max(1));
        let tour = sw * NB_GLYPHES;
        let mut px = vec![0u8; w * NB_GLYPHES * h * 4];
        for y in 0..h { for x in 0..w * NB_GLYPHES {
            let (x0, x1) = (x as f32 * sw as f32 / w as f32, (x + 1) as f32 * sw as f32 / w as f32);
            let (y0, y1) = (y as f32 * sh as f32 / h as f32, (y + 1) as f32 * sh as f32 / h as f32);
            let (mut s, mut p) = (0.0, 0.0);
            for j in y0 as usize..(y1.ceil() as usize).min(sh) { for i in x0 as usize..(x1.ceil() as usize).min(tour) {
                let k = ((i + 1) as f32).min(x1) - (i as f32).max(x0); let l = ((j + 1) as f32).min(y1) - (j as f32).max(y0);
                s += GLYPHES[j * tour + i] as f32 * k * l; p += k * l;
            } }
            let v = (s / p.max(1e-4)).round() as u8;
            let q = (y * w * NB_GLYPHES + x) * 4;
            px[q..q + 4].copy_from_slice(&[v, v, v, 255]);
        } }
        self.texture((w * NB_GLYPHES) as u32, h as u32, Some(&px))
    }
    /// Vue de rendu d'une texture, créée une seule fois.
    pub unsafe fn vue(&self, t: &Tex) -> Result<ID3D11RenderTargetView> {
        if let Some(v) = t.cible.get() { return Ok(v.clone()); }
        let v = self.rtv(&t.tex)?;
        let _ = t.cible.set(v.clone());
        Ok(v)
    }
    pub unsafe fn rtv(&self, t: &ID3D11Texture2D) -> Result<ID3D11RenderTargetView> {
        let mut r = None;
        self.d.CreateRenderTargetView(t, None, Some(&mut r))?;
        Ok(r.unwrap())
    }
    /// Dessine un fond dans une cible de w × h. Rend false s'il n'y a encore rien à montrer.
    pub unsafe fn dessine(&self, s: &Source, f: &Fond, cible: &ID3D11RenderTargetView, tampon: &mut Tampon, w: u32, h: u32, so: &Souris, o: (f32, f32)) -> Result<bool> {
        let mut k = Cste { res: [w as f32, h as f32], t: (s.t % 36000.0) as f32, force: f.force, ..Default::default() };
        k.souris = [so.x, so.y, so.la, 0.0];
        // seuls comptent les effets qui bougent en ce moment : au repos, on dessine droit dans la fenêtre
        let eff = [
            f.parallaxe, f.ondes && so.gouttes.iter().any(|g| g[3] > 0.0), f.halo && so.la > 0.003,
            f.trainee && so.queue.iter().any(|x| x[2] > 0.0 && x[2] < 1.0)
        ];
        let nu = !eff.contains(&true) && f.lumiere == 1.0 && f.saturation == 1.0 && f.flou == 0.0;
        let te = TEINTES[f.teinte.min(TEINTES.len() - 1)];
        k.teinte = [te[0], te[1], te[2], 1.0];
        let (srv, sw, sh) = match &s.g {
            Genre::Ascii(ps, a) => {
                let taille = f.taille.clamp(0.5, 2.5);
                if tampon.scene.as_ref().map(|t| (t.w, t.h) != (w, h)).unwrap_or(true) { tampon.scene = Some(self.texture(w, h, None)?); tampon.grille = None; }
                if tampon.grille.as_ref().map(|g| g.taille != taille).unwrap_or(true) {
                    let gh = (90.0 / taille).round().max(8.0);
                    let gw = (w as f32 / (h as f32 / gh * 2.0 / 3.0)).round().max(8.0);
                    tampon.grille = Some(Grille {
                        sim: self.texture(gw as u32, gh as u32, None)?, a: self.texture(gw as u32, gh as u32, None)?,
                        b: self.texture(gw as u32, gh as u32, None)?, glyphes: self.glyphes(w as f32 / gw, h as f32 / gh)?, w: gw as u32,
                        h: gh as u32, taille, fait: [-1.0; 3]
                    });
                }
                let (g, t) = (tampon.grille.as_mut().unwrap(), tampon.scene.as_ref().unwrap());
                let instant = if s.pas >= 0.0 { s.fige } else { s.t };
                // aucun effet ni réglage par-dessus : on écrit droit dans la fenêtre, une passe plein écran de moins
                let direct = nu;
                let c4 = |c: [f32; 3]| [c[0], c[1], c[2], 1.0];
                let te = TEINTES[f.teinte.min(TEINTES.len() - 1)];
                let mut q = CsteA {
                    grid: [g.w as f32, g.h as f32], aspect: w as f32 / h as f32, t: ((instant + 20.0) % 240.0) as f32, n: 30.0, i: f.intensite,
                    halo: a.halo, cols: NB_GLYPHES as f32, c: a.c.map(c4), teinte: [te[0], te[1], te[2], if f.teinte > 0 { 1.0 } else { 0.0 }],
                    res: [w as f32, h as f32], dir: [1.0, 0.0], premier: 1.0, vide: [0.0; 3]
                };
                self.c.PSSetConstantBuffers(1, Some(&[Some(self.cba.clone())]));
                let cle = [q.t, f.intensite, f.teinte as f32];
                let refait = g.fait != cle;
                g.fait = if direct { [-1.0; 3] } else { cle };
                if refait {
                self.c.UpdateSubresource(&self.cba, 0, None, &q as *const _ as _, 0, 0);
                self.passe(&self.vue(&g.sim)?, g.w, g.h, ps, &[], &k);
                self.passe(&self.vue(&g.a)?, g.w, g.h, &self.flou, &[&g.sim.srv], &k);
                q.dir = [0.0, 0.7]; q.premier = 0.0;
                self.c.UpdateSubresource(&self.cba, 0, None, &q as *const _ as _, 0, 0);
                self.passe(&self.vue(&g.b)?, g.w, g.h, &self.flou, &[&g.a.srv], &k);
                if direct {
                    self.passe(cible, w, h, &self.ecrit, &[&g.sim.srv, &g.b.srv, &g.glyphes.srv], &k);
                    self.c.PSSetShaderResources(0, Some(&[None, None, None]));
                    return Ok(true);
                }
                self.passe(&self.vue(t)?, w, h, &self.ecrit, &[&g.sim.srv, &g.b.srv, &g.glyphes.srv], &k);
                }
                (&t.srv, w, h)
            }
            Genre::Scene(ps) => {
                // les scènes douces se calculent plus petit : invisible à l'œil, trois fois moins de travail
                let q = if matches!(f.scene(), Some("encre")) { 0.5 } else { 1.0 };
                if nu && q == 1.0 { self.passe(cible, w, h, ps, &[], &k); return Ok(true); }
                let (tw, th) = (((w as f32 * q) as u32).max(16), ((h as f32 * q) as u32).max(16));
                if tampon.scene.as_ref().map(|t| (t.w, t.h) != (tw, th)).unwrap_or(true) { tampon.scene = Some(self.texture(tw, th, None)?); }
                let t = tampon.scene.as_ref().unwrap();
                k.res = [tw as f32, th as f32];
                self.passe(&self.vue(t)?, tw, th, ps, &[], &k);
                k.res = [w as f32, h as f32];
                (&t.srv, tw, th)
            }
            _ => match &s.tex { Some(t) => (&t.srv, t.w, t.h), None => return Ok(false) },
        };
        let (ie, ii) = (w as f32 / h as f32, sw as f32 / sh as f32);
        let (a, b) = if ii > ie { (ie / ii, 1.0) } else { (1.0, ii / ie) };
        k.cad = match f.cadrage.as_str() { "etirer" => [1.0, 1.0, 0.0, 0.0], "ajuster" => [1.0 / b, 1.0 / a, 0.0, 0.0], _ => [a, b, 0.0, 0.0] };
        let q = |v: bool| if v { 1.0 } else { 0.0 };
        k.reg = [f.lumiere, f.saturation, f.flou, q(f.cadrage == "ajuster")];
        // un effet au repos ne coûte rien : sans goutte vivante, chaque pixel n'a pas à en parcourir seize
        k.eff = eff.map(q);
        for (d, g) in k.gouttes.iter_mut().zip(&so.gouttes) { *d = [g[0] - o.0, g[1] - o.1, g[2], g[3]]; }
        for (d, g) in k.queue.iter_mut().zip(&so.queue) { *d = [g[0] - o.0, g[1] - o.1, g[2], 0.0]; }
        self.passe(cible, w, h, &self.fin, &[srv], &k);
        self.c.PSSetShaderResources(0, Some(&[None]));
        Ok(true)
    }
    /// Rendu hors écran, relu en mémoire : vignettes et essais.
    pub unsafe fn cliche(&self, s: &Source, f: &Fond, w: u32, h: u32, so: &Souris) -> Result<Vec<u8>> {
        let t = self.texture(w, h, None)?;
        if !self.dessine(s, f, &self.rtv(&t.tex)?, &mut Tampon::default(), w, h, so, (0.0, 0.0))? { return Err(Error::empty()); }
        let mut l = None;
        self.d.CreateTexture2D(
            &D3D11_TEXTURE2D_DESC {
                Width: w, Height: h, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_STAGING, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                ..Default::default()
            },
            None, Some(&mut l)
        )?;
        let l = l.unwrap();
        self.c.CopyResource(&l, &t.tex);
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        self.c.Map(&l, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
        let mut px = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h { px.extend_from_slice(std::slice::from_raw_parts((m.pData as *const u8).add((y * m.RowPitch) as usize), (w * 4) as usize)); }
        self.c.Unmap(&l, 0);
        for p in px.chunks_exact_mut(4) { p[3] = 255; }
        Ok(px)
    }
    /// Vignette de la galerie. Les vidéos passent par l'Explorateur, qui en a souvent déjà une.
    pub unsafe fn fabrique_vignette(&mut self, f: &Fond) {
        if fichier_vignette(&f.chemin).exists() { return; }
        // toutes prêtes : pas la peine de compiler six scènes pour ouvrir la galerie
        if let Some(a) = f.ascii() {
            let r = (|| -> Result<Vec<u8>> {
                let s = self.wic.CreateStream()?;
                s.InitializeFromMemory(a.vignette)?;
                let d = self.wic.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
                Ok(pixels_wic(&self.wic, &d.GetFrame(0)?.cast()?, 4096)?.2)
            })();
            if let Ok(p) = r { let _ = std::fs::write(fichier_vignette(&f.chemin), p); }
            return;
        }
        let px = if VIDEOS.contains(&ext(&f.chemin).as_str()) { apercu_explorateur(&f.chemin) } else {
            let f = Fond { parallaxe: false, ondes: false, ..f.clone() };
            self.ouvre(&f).ok().and_then(|mut s| { s.t = 21.0; self.cliche(&s, &f, VIG.0, VIG.1, &Souris { x: 0.62, y: 0.45, ..Default::default() }).ok() })
        };
        if let Some(p) = px { let _ = std::fs::write(fichier_vignette(&f.chemin), p); }
    }
}
/// Souris vue par un écran : tout est en hauteurs d'écran, sauf x et y (0 à 1).
#[derive(Clone, Default)]
pub struct Souris { pub x: f32, pub y: f32, pub la: f32, pub gouttes: [[f32; 4]; 16], pub queue: [[f32; 4]; 16] }
