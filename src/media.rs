//! Musique en cours, quelle que soit l'appli (Spotify, navigateur...), via les commandes multimédia de Windows.
use crate::gfx::Img;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::Interface;
use windows::Media::Control::*;

#[derive(Clone, Default)]
pub struct Morceau { pub titre: String, pub artiste: String, pub appli: String, pub joue: bool, pub pos: f64, pub duree: f64, pub releve: Option<Instant>, pub pochette: Option<(u64, Arc<Img>)> }
impl Morceau {
    pub fn position(&self) -> f64 {
        let p = self.pos + if self.joue { self.releve.map(|r| r.elapsed().as_secs_f64()).unwrap_or(0.0) } else { 0.0 };
        if self.duree > 0.0 { p.min(self.duree) } else { p }
    }
}
pub enum Ordre { Pause, Suivant, Precedent, Va(f64) }
pub type Partage = Arc<Mutex<Option<Morceau>>>;

pub fn demarre(reveil: impl Fn() + Send + 'static) -> (Partage, Sender<Ordre>) {
    let p: Partage = Default::default();
    let (tx, rx) = channel();
    let q = p.clone();
    std::thread::spawn(move || boucle(q, rx, reveil));
    (p, tx)
}
fn boucle(p: Partage, rx: Receiver<Ordre>, reveil: impl Fn()) {
    unsafe { let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED); }
    let mut g: Option<GlobalSystemMediaTransportControlsSessionManager> = None;
    // pochette du morceau en cours : (titre, essais, image). Certaines applis l'envoient en retard, ou redonnent d'abord celle du morceau d'avant : on relit deux fois
    let mut po: (String, u32, Option<(u64, Arc<Img>)>) = Default::default();
    loop {
        if g.is_none() { g = GlobalSystemMediaTransportControlsSessionManager::RequestAsync().and_then(|a| a.join()).ok(); }
        let s = g.as_ref().and_then(|g| g.GetCurrentSession().ok());
        let m = s.as_ref().and_then(|s| lit(s).ok()).filter(|m| !m.titre.is_empty()).map(|mut m| {
            let cle = format!("{}|{}", m.titre, m.artiste);
            if po.0 != cle { po = (cle, 0, None); }
            po.1 = (po.1 + 1).min(9);
            if (po.2.is_none() && po.1 < 7) || po.1 == 3 || po.1 == 6 {
                if let Some(i) = s.as_ref().and_then(|s| unsafe { image(s) }) { let k = crate::util::graine_px(&i.px); if po.2.as_ref().map(|p| p.0) != Some(k) { po.2 = Some((k, Arc::new(i))); } }
            }
            m.pochette = po.2.clone();
            m
        });
        {
            let mut v = p.lock().unwrap();
            let change = match (&*v, &m) { (Some(a), Some(b)) => a.titre != b.titre || a.joue != b.joue || a.artiste != b.artiste, (None, None) => false, _ => true };
            *v = m;
            drop(v);
            if change { reveil(); }
        }
        match rx.recv_timeout(Duration::from_millis(if s.is_some() { 700 } else { 2000 })) {
            Ok(o) => if let Some(s) = s {
                let _ = match o {
                    Ordre::Pause => s.TryTogglePlayPauseAsync().and_then(|a| a.join()),
                    Ordre::Suivant => s.TrySkipNextAsync().and_then(|a| a.join()),
                    Ordre::Precedent => s.TrySkipPreviousAsync().and_then(|a| a.join()),
                    Ordre::Va(x) => s.TryChangePlaybackPositionAsync((x * 1e7) as i64).and_then(|a| a.join()),
                };
                std::thread::sleep(Duration::from_millis(120));
            },
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
            _ => {}
        }
    }
}
fn lit(s: &GlobalSystemMediaTransportControlsSession) -> windows::core::Result<Morceau> {
    let pr = s.TryGetMediaPropertiesAsync()?.join()?;
    let joue = s.GetPlaybackInfo()?.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    let (mut pos, mut duree) = (0.0, 0.0);
    if let Ok(t) = s.GetTimelineProperties() {
        let deb = t.StartTime()?.Duration;
        duree = (t.EndTime()?.Duration - deb) as f64 / 1e7;
        pos = (t.Position()?.Duration - deb) as f64 / 1e7;
        // les applis ne publient leur position que de temps en temps : on rattrape le retard
        if joue {
            let maj = t.LastUpdatedTime()?.UniversalTime; // 100 ns depuis 1601
            let ici = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as i64 / 100 + 116_444_736_000_000_000).unwrap_or(maj);
            if maj > 116_444_736_000_000_000 { pos += ((ici - maj) as f64 / 1e7).clamp(0.0, 36000.0); }
        }
        if duree > 0.0 { pos = pos.min(duree); }
    }
    Ok(Morceau { titre: pr.Title()?.to_string(), artiste: pr.Artist()?.to_string(), appli: s.SourceAppUserModelId()?.to_string(), joue, pos, duree, releve: Some(Instant::now()), pochette: None })
}
/// Pochette en 128 × 128, coins arrondis.
unsafe fn image(s: &GlobalSystemMediaTransportControlsSession) -> Option<Img> {
    decode(&s.TryGetMediaPropertiesAsync().ok()?.join().ok()?.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?.cast().ok()?, 128, 0.22)
}
/// Image quelconque ramenée à un carré de `t` pixels. `rond` : rayon des coins, en part du côté.
pub unsafe fn decode(f: &windows::Storage::Streams::IRandomAccessStream, t: u32, rond: f32) -> Option<Img> {
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::*;
    let flux: IStream = windows::Win32::System::WinRT::CreateStreamOverRandomAccessStream(f).ok()?;
    let w: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
    let d = w.CreateDecoderFromStream(&flux, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?.GetFrame(0).ok()?;
    let (mut iw, mut ih) = (0, 0);
    d.GetSize(&mut iw, &mut ih).ok()?;
    if iw == 0 || ih == 0 { return None; }
    // carré du milieu
    let c = iw.min(ih);
    let co = w.CreateBitmapClipper().ok()?;
    co.Initialize(&d, &WICRect { X: ((iw - c) / 2) as i32, Y: ((ih - c) / 2) as i32, Width: c as i32, Height: c as i32 }).ok()?;
    let e = w.CreateBitmapScaler().ok()?;
    e.Initialize(&co, t, t, WICBitmapInterpolationModeFant).ok()?;
    let v = w.CreateFormatConverter().ok()?;
    v.Initialize(&e, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).ok()?;
    let mut px = vec![0u8; (t * t * 4) as usize];
    v.CopyPixels(std::ptr::null(), t * 4, &mut px).ok()?;
    let ray = t as f32 * rond;
    if rond > 0.0 { for (n, p) in px.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((n as u32 % t) as f32 + 0.5, (n as u32 / t) as f32 + 0.5);
        let bord = |a: f32| (ray - a).max(a - (t as f32 - ray)).max(0.0);
        let k = (ray + 0.5 - bord(x).hypot(bord(y))).clamp(0.0, 1.0);
        if k < 1.0 { for q in p { *q = (*q as f32 * k) as u8; } }
    } }
    Some(Img { w: t, h: t, px })
}
