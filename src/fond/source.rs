//! Ce que montre un fond : image, GIF, vidéo, scène ou shader. L'ouvrir et le faire avancer.
use super::moteur::*;
use super::biblio::*;
use crate::socle::{fichiers::*, formats::*};
use crate::systeme::image::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Direct3D::Fxc::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;
use windows::core::*;

pub const RELANCE: &str = "relance";
pub enum Genre {
    Scene(ID3D11PixelShader),
    Ascii(ID3D11PixelShader, &'static Ascii),
    Image,
    Gif(Gif),
    Video { m: IMFMediaEngine, evt: Rc<Evt>, _n: IMFMediaEngineNotify },
}
pub struct Evt {
    /// Dernière image reçue (temps réel de la source), et image en mémoire quand la carte graphique ne décode pas.
    pub vue: std::cell::Cell<f64>, pub instant: std::cell::Cell<f64>, pub bmp: Option<RefCell<Option<IWICBitmap>>>, pub ne: Instant, pub muet: bool, pub fin: std::cell::Cell<Option<Instant>>, pub pret: std::cell::Cell<bool>, pub erreur: std::cell::Cell<u32> }
pub struct Source { pub chemin: String, pub g: Genre, pub tex: Option<Tex>, pub arretee: bool, pub t: f64,
    /// Temps réel écoulé, dernière image ASCII comptée, et instant qu'elle montre.
    pub mur: f64, pub pas: f64, pub fige: f64, pub neuve: bool, pub vit: f32, pub vol: f32, pub vue: bool }
/// Sans cet arrêt explicite, Windows garde le décodeur et ses images en mémoire.
impl Drop for Source { fn drop(&mut self) { if let Genre::Video { m, .. } = &self.g { unsafe { let _ = m.Shutdown(); } } } }
pub struct Gif {
    pub d: IWICBitmapDecoder, pub w: IWICImagingFactory, pub n: u32, pub i: u32, pub toile: Vec<u8>, pub sauve: Vec<u8>, pub larg: u32, pub haut: u32,
    pub reste: f64, pub jete: (u32, [u32; 4])
}
impl Gif {
    pub unsafe fn new(d: IWICBitmapDecoder, w: IWICImagingFactory, n: u32) -> Result<Gif> {
        let q = d.GetMetadataQueryReader();
        let v = |c: PCWSTR| q.as_ref().ok().and_then(|q| nombre(q, c));
        let (mut a, mut b) = (0, 0);
        d.GetFrame(0)?.GetSize(&mut a, &mut b)?;
        let (larg, haut) = (v(w!("/logscrdesc/Width")).unwrap_or(a).max(1), v(w!("/logscrdesc/Height")).unwrap_or(b).max(1));
        Ok(Gif { d, w, n, i: 0, toile: vec![0; (larg * haut * 4) as usize], sauve: vec![], larg, haut, reste: 0.0, jete: (0, [0; 4]) })
    }
    /// Pose l'image suivante sur la toile, comme le format le demande.
    pub unsafe fn avance(&mut self) -> Result<()> {
        if self.i == 0 { self.toile.fill(0); self.jete = (0, [0; 4]); }
        let (l, h) = (self.larg, self.haut);
        match self.jete {
            (2, [x, y, w, k]) => for j in y..(y + k).min(h) {
                let a = ((j * l + x.min(l)) * 4) as usize;
                let b = ((j * l + (x + w).min(l)) * 4) as usize;
                self.toile[a..b].fill(0);
            },
            (3, _) if self.sauve.len() == self.toile.len() => self.toile.copy_from_slice(&self.sauve),
            _ => {}
        }
        let f = self.d.GetFrame(self.i)?;
        let q = f.GetMetadataQueryReader();
        let v = |c: PCWSTR| q.as_ref().ok().and_then(|q| nombre(q, c)).unwrap_or(0);
        let (x, y) = (v(w!("/imgdesc/Left")), v(w!("/imgdesc/Top")));
        let jete = v(w!("/grctlext/Disposal"));
        let d = v(w!("/grctlext/Delay"));
        let (w, k, px) = pixels_wic(&self.w, &f.cast()?, u32::MAX)?;
        if jete == 3 { self.sauve = self.toile.clone(); }
        for j in 0..k {
            for i in 0..w {
                let (a, b) = (x + i, y + j);
                if a >= l || b >= h { continue; }
                let s = ((j * w + i) * 4) as usize;
                if px[s + 3] > 127 { let t = ((b * l + a) * 4) as usize; self.toile[t..t + 4].copy_from_slice(&px[s..s + 4]); }
            }
        }
        self.jete = (jete, [x, y, w, k]);
        // comme les navigateurs : les délais nuls valent un dixième de seconde
        self.reste = (self.reste + if d < 2 { 0.1 } else { d as f64 / 100.0 }).max(0.0);
        self.i = (self.i + 1) % self.n;
        Ok(())
    }
}
#[implement(IMFMediaEngineNotify)]
pub struct Ecoute { pub file: std::sync::Arc<std::sync::Mutex<Vec<(u32, u32)>>> }
impl IMFMediaEngineNotify_Impl for Ecoute_Impl {
    fn EventNotify(&self, e: u32, a: usize, _b: u32) -> Result<()> {
        if e == MF_MEDIA_ENGINE_EVENT_ERROR.0 as u32 || e == MF_MEDIA_ENGINE_EVENT_ENDED.0 as u32
            || e == MF_MEDIA_ENGINE_EVENT_CANPLAY.0 as u32
            || e == MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA.0 as u32 { self.file.lock().unwrap().push((e, a as u32)); }
        Ok(())
    }
}
pub unsafe fn nombre(q: &IWICMetadataQueryReader, c: PCWSTR) -> Option<u32> {
    let mut v = windows::Win32::System::Com::StructuredStorage::PROPVARIANT::default();
    q.GetMetadataByName(c, &mut v).ok()?;
    windows::Win32::System::Com::StructuredStorage::PropVariantToUInt32(&v).ok()
}
pub unsafe fn apercu_explorateur(p: &str) -> Option<Vec<u8>> {
    use windows::Win32::UI::Shell::*;
    let i: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(p), None).ok()?;
    let b = i.GetImage(SIZE { cx: VIG.0 as i32, cy: VIG.1 as i32 }, SIIGBF_THUMBNAILONLY | SIIGBF_RESIZETOFIT).ok()?;
    let o = hbitmap_img(b, false);
    let _ = DeleteObject(b.into());
    let Img { w, h, px } = o?;
    let (w, h) = (w as i32, h as i32);
    if w < 8 || h < 8 { return None; }
    // recadrée pour remplir la vignette
    let (vw, vh) = (VIG.0 as f32, VIG.1 as f32);
    let k = (vw / w as f32).max(vh / h as f32);
    let mut s = Vec::with_capacity((VIG.0 * VIG.1 * 4) as usize);
    for y in 0..VIG.1 { for x in 0..VIG.0 {
        let sx = (((x as f32 + 0.5 - vw / 2.0) / k + w as f32 / 2.0) as i32).clamp(0, w - 1);
        let sy = (((y as f32 + 0.5 - vh / 2.0) / k + h as f32 / 2.0) as i32).clamp(0, h - 1);
        let q = ((sy * w + sx) * 4) as usize;
        s.extend_from_slice(&[px[q], px[q + 1], px[q + 2], 255]);
    } }
    Some(s)
}
impl Moteur {
    pub unsafe fn ouvre(&mut self, f: &Fond) -> std::result::Result<Source, String> {
        let s = |g, tex| Source {
            chemin: f.chemin.clone(), g, tex, arretee: false, t: 0.0, mur: 0.0, pas: -1.0, fige: 0.0, neuve: true, vit: -1.0, vol: -1.0, vue: false
        };
        let e = ext(&f.chemin);
        if let Some(a) = f.ascii() {
            let mut p = None;
            // déjà compilé dans l'exe ; `ascii.hlsl` ne sert que si la carte graphique refuse cette version, ou pour la refaire
            if std::env::var_os("ILOTS_COMPILE").is_some() || self.d.CreatePixelShader(a.pret, None, Some(&mut p)).is_err() {
                let b = compile_garde(&code_ascii(a.cle).ok_or("scène inconnue")?, s!("ps"), s!("ps_4_0")).map_err(|e| {
                    journal(&format!("fond « {} » : {e}", f.nom));
                    "Cette scène ne se compile pas sur ce PC".to_string()
                })?;
                self.d.CreatePixelShader(&b, None, Some(&mut p)).map_err(|e| e.message())?;
            }
            return Ok(s(Genre::Ascii(p.unwrap(), a), None));
        }
        if f.scene().is_some() || e == "hlsl" {
            let code = match f.scene() {
                Some(n) => code_scene(n).ok_or("scène inconnue")?.to_string(),
                None => std::fs::read_to_string(&f.chemin).map_err(|_| "Fichier introuvable")?
            };
            let b = compile(&habille(&code), s!("ps"), s!("ps_4_0"), D3DCOMPILE_OPTIMIZATION_LEVEL3).map_err(|e| {
                journal(&format!("fond « {} » : {e}", f.nom));
                format!("Erreur HLSL : {}", e.lines().next().unwrap_or(""))
            })?;
            let mut p = None;
            self.d.CreatePixelShader(&b, None, Some(&mut p)).map_err(|e| e.message())?;
            return Ok(s(Genre::Scene(p.unwrap()), None));
        }
        if !std::path::Path::new(&f.chemin).exists() { return Err("Fichier introuvable".into()); }
        if IMAGES.contains(&e.as_str()) {
            let r = (|| -> Result<Source> {
                let d = self.wic.CreateDecoderFromFilename(&HSTRING::from(&f.chemin), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
                let n = d.GetFrameCount()?;
                if e == "gif" && n > 1 {
                    let mut g = Gif::new(d, self.wic.clone(), n)?;
                    g.avance()?;
                    let t = self.texture(g.larg, g.haut, Some(&g.toile))?;
                    return Ok(s(Genre::Gif(g), Some(t)));
                }
                let (w, h, px) = pixels_wic(&self.wic, &d.GetFrame(0)?.cast()?, 4096)?;
                Ok(s(Genre::Image, Some(self.texture(w, h, Some(&px))?)))
            })();
            return r.map_err(|x| { journal(&format!("image illisible {} : {x}", f.chemin)); "Image illisible par Windows".into() });
        }
        let file = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
        let r = (|| -> Result<Source> {
            let n: IMFMediaEngineNotify = Ecoute { file: file.clone() }.into();
            let mut a = None;
            MFCreateAttributes(&mut a, 3)?;
            let a = a.unwrap();
            a.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &n)?;
            let sans = self.mgr.is_none() || self.sans_carte.contains(&f.chemin);
            if let Some(m) = self.mgr.as_ref().filter(|_| !sans) { a.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, m)?; }
            a.SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32)?;
            let u: IMFMediaEngineClassFactory = CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
            // son coupé : la piste audio n'est même pas décodée
            let m = u.CreateInstance(if self.muet { MF_MEDIA_ENGINE_FORCEMUTE.0 as u32 } else { 0 }, &a)?;
            let _ = m.SetLoop(true);
            let _ = m.SetMuted(true);
            let _ = m.SetAutoPlay(true);
            m.SetSource(&BSTR::from(&f.chemin))?;
            let _ = m.Load();
            let evt = Rc::new(Evt {
                vue: Default::default(), instant: std::cell::Cell::new(-1.0), bmp: sans.then(Default::default), ne: Instant::now(), muet: self.muet,
                fin: Default::default(), pret: Default::default(), erreur: Default::default()
            });
            Ok(s(Genre::Video { m, evt, _n: n }, None))
        })();
        let r = r.map_err(|x| { journal(&format!("vidéo illisible {} : {x}", f.chemin)); "Lecture vidéo indisponible sur ce PC".to_string() })?;
        self.files.retain(|x| x.0 != f.chemin);
        self.files.push((f.chemin.clone(), file));
        Ok(r)
    }
    /// Fait vivre une source : vrai s'il y a une nouvelle image à montrer.
    pub unsafe fn anime(&mut self, s: &mut Source, f: &Fond, dt: f64, volume: f32) -> std::result::Result<bool, String> {
        let vit = f.vitesse.clamp(0.1, 4.0);
        s.t += dt * vit as f64;
        s.mur += dt;
        let premiere = std::mem::take(&mut s.neuve);
        match &mut s.g {
            Genre::Scene(_) => Ok(true),
            // entre deux images voulues, rien n'est recalculé
            Genre::Ascii(..) => {
                let n = (s.mur * self.ascii_s as f64).floor();
                let v = premiere || n != s.pas || self.ascii_s as f64 * dt >= 0.9;
                s.pas = n;
                if v { s.fige = s.t; }
                Ok(v)
            }
            Genre::Image => Ok(premiere),
            Genre::Gif(g) => {
                g.reste -= dt * vit as f64;
                if g.reste > 0.0 { return Ok(premiere); }
                g.avance().map_err(|_| "GIF abîmé".to_string())?;
                if let Some(t) = &s.tex { self.c.UpdateSubresource(&t.tex, 0, None, g.toile.as_ptr() as _, g.larg * 4, 0); }
                Ok(true)
            }
            Genre::Video { m, evt, .. } => {
                if let Some((_, q)) = self.files.iter().find(|x| x.0 == s.chemin) {
                    for (e, a) in q.lock().unwrap().drain(..) {
                        if e == MF_MEDIA_ENGINE_EVENT_ERROR.0 as u32 { evt.erreur.set(a.max(1)); } else if e == MF_MEDIA_ENGINE_EVENT_ENDED.0 as u32 {
                            evt.fin.set(Some(Instant::now()));
                            let _ = m.SetCurrentTime(0.0);
                            let _ = m.Play();
                        } else { if !evt.pret.replace(true) && !s.arretee { let _ = m.Play(); } }
                    }
                }
                match evt.erreur.get() {
                    0 => {}
                    1 | 2 => return Err("Lecture interrompue".into()),
                    3 => return Err("Vidéo abîmée ou codec absent".into()),
                    _ => return Err("Format non lu : codec à installer depuis le Microsoft Store".into())
                }
                // le son vient d'être demandé, ou coupé : il se choisit à l'ouverture
                if evt.muet != (volume <= 0.0) { return Err(RELANCE.into()); }
                if s.tex.is_none() && !s.arretee && evt.ne.elapsed().as_secs() >= 20 { return Err("Cette vidéo ne démarre pas".into()); }
                if !evt.pret.get() { return Ok(false); }
                if s.vit != vit { s.vit = vit; let _ = m.SetPlaybackRate(vit as f64); }
                if s.vol != volume { s.vol = volume; let _ = m.SetMuted(volume <= 0.0); let _ = m.SetVolume(volume as f64); }
                let mut pts = 0;
                // S_FALSE : pas de nouvelle image, et la fonction de la bibliothèque le confond avec un succès
                if (Interface::vtable(&*m).OnVideoStreamTick)(m.as_raw(), &mut pts) != S_OK || (s.mur > 3.0 && evt.bmp.is_none() && std::env::var_os("ILOTS_ESSAI_FIGE").is_some()) {
                    // finie et restée figée : la boucle de Windows n'a pas pris, on rouvre
                    if evt.fin.get().map(|t| t.elapsed().as_millis() > 700).unwrap_or(false) { return Err(RELANCE.into()); }
                    // une vidéo qui joue donne une image au moins toutes les quelques secondes
                    let t = s.mur - evt.vue.get();
                    // le temps avance encore : sans doute une image fixe dans la vidéo, on patiente davantage
                    if s.tex.is_some() && (t >= 12.0 || (t >= 4.0 && (m.GetCurrentTime() - evt.instant.replace(m.GetCurrentTime())).abs() < 0.001)) {
                        let rapide = evt.bmp.is_none();
                        // un gel isolé (réveil, pilote) ne condamne pas la carte graphique ; deux en cinq minutes, si
                        let recidive = self.gels.iter().any(|g| g.0 == s.chemin && g.1.elapsed().as_secs() < 300);
                        self.gels.retain(|g| g.0 != s.chemin); self.gels.push((s.chemin.clone(), Instant::now()));
                        journal(&format!(
                            "vidéo figée à {:.1} s sur {:.1} (prête {}, réseau {}, en pause {}, finie {}) : relance {}", m.GetCurrentTime(),
                            m.GetDuration(), m.GetReadyState(), m.GetNetworkState(), m.IsPaused().as_bool(), m.IsEnded().as_bool(),
                            if !rapide { "abandonnée" } else if recidive { "sans la carte graphique" } else { "simple" }
                        ));
                        if !rapide { return Err("Cette vidéo se fige sur ce PC".into()); }
                        if recidive && !self.sans_carte.contains(&s.chemin) { self.sans_carte.push(s.chemin.clone()); }
                        return Err(RELANCE.into());
                    }
                    return Ok(premiere && s.tex.is_some());
                }
                evt.fin.set(None);
                evt.vue.set(s.mur);
                if s.tex.is_none() {
                    let (mut w, mut h) = (0, 0);
                    m.GetNativeVideoSize(Some(&mut w), Some(&mut h)).map_err(|e| e.message())?;
                    if w == 0 || h == 0 { return Err("Ce fichier ne contient pas d'image".into()); }
                    // plus grande que l'écran, elle n'apporte rien et coûte à chaque image
                    let (sw, sh) = if evt.bmp.is_some() { (1920, 1080) } else { self.ecran };
                    let k = (sw as f32 / w as f32).max(sh as f32 / h as f32).min(1.0);
                    journal(&format!(
                        "vidéo {w}×{h}, {:.1} s, décodée par {}", m.GetDuration(),
                        if evt.bmp.is_some() { "le processeur" } else { "la carte graphique" }
                    ));
                    s.tex = Some(self.texture((w as f32 * k) as u32, (h as f32 * k) as u32, None).map_err(|e| e.message())?);
                }
                let t = s.tex.as_ref().unwrap();
                let rc = RECT { left: 0, top: 0, right: t.w as i32, bottom: t.h as i32 };
                (|| -> Result<()> {
                    let Some(b) = &evt.bmp else { return m.TransferVideoFrame(&t.tex, None, &rc, None) };
                    // sans la carte graphique, Windows ne sait copier que vers une image en mémoire
                    let mut b = b.borrow_mut();
                    if b.is_none() { *b = Some(self.wic.CreateBitmap(t.w, t.h, &GUID_WICPixelFormat32bppBGR, WICBitmapCacheOnLoad)?); }
                    let b = b.as_ref().unwrap();
                    if m.TransferVideoFrame(b, None, &rc, None).is_err() { return m.TransferVideoFrame(&t.tex, None, &rc, None); }
                    let v = b.Lock(&WICRect { X: 0, Y: 0, Width: t.w as i32, Height: t.h as i32 }, WICBitmapLockRead.0 as u32)?;
                    let (mut n, mut p) = (0, std::ptr::null_mut());
                    v.GetDataPointer(&mut n, &mut p)?;
                    self.c.UpdateSubresource(&t.tex, 0, None, p as _, v.GetStride()?, 0);
                    Ok(())
                })().map_err(|e| { journal(&format!("image vidéo : {e}")); "La carte graphique refuse cette vidéo".to_string() })?;
                Ok(true)
            }
        }
    }
    pub unsafe fn pause(&self, s: &mut Source, p: bool) {
        if s.arretee == p { return; }
        s.arretee = p;
        if let Genre::Video { evt, .. } = &s.g { evt.vue.set(s.mur); }
        if let Genre::Video { m, .. } = &s.g { let _ = if p { m.Pause() } else { m.Play() }; }
        s.neuve = true;
    }
}
