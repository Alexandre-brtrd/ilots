//! Musique en cours, quelle que soit l'appli (Spotify, navigateur...), via les commandes multimédia de Windows.
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Media::Control::*;

#[derive(Clone, Default)]
pub struct Morceau { pub titre: String, pub artiste: String, pub appli: String, pub joue: bool, pub pos: f64, pub duree: f64, pub releve: Option<Instant> }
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
    loop {
        if g.is_none() { g = GlobalSystemMediaTransportControlsSessionManager::RequestAsync().and_then(|a| a.join()).ok(); }
        let s = g.as_ref().and_then(|g| g.GetCurrentSession().ok());
        let m = s.as_ref().and_then(|s| lit(s).ok()).filter(|m| !m.titre.is_empty());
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
    Ok(Morceau { titre: pr.Title()?.to_string(), artiste: pr.Artist()?.to_string(), appli: s.SourceAppUserModelId()?.to_string(), joue, pos, duree, releve: Some(Instant::now()) })
}
