//! Volume général et batterie : lus chaque seconde par le fil d'affichage, sans fil à part.
use crate::systeme::processus::alimentation;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::System::Com::*;
use windows::core::*;

#[derive(Default)]
pub struct Audio { vol: Option<IAudioEndpointVolume>, id: String, liste: Option<IMMDeviceEnumerator> }
impl Audio {
    /// Suit le périphérique par défaut (casque branché, changement de sortie...).
    pub unsafe fn suit(&mut self) {
        let r = (|| -> Result<()> {
            let e = match &self.liste {
                Some(e) => e.clone(),
                None => { let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?; self.liste = Some(e.clone()); e }
            };
            let d = e.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            let p = d.GetId()?;
            let id = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as _));
            // même identifiant mais interface morte : service audio redémarré, casque revenu
            if id != self.id || self.volume().is_none() {
                self.vol = Some(d.Activate(CLSCTX_ALL, None)?);
                self.id = id;
            }
            Ok(())
        })();
        if r.is_err() { *self = Audio::default(); }
    }
    pub unsafe fn volume(&self) -> Option<(f32, bool)> {
        let v = self.vol.as_ref()?;
        Some((v.GetMasterVolumeLevelScalar().ok()?, v.GetMute().ok()?.as_bool()))
    }
    pub unsafe fn fixe(&self, x: f32) {
        if let Some(v) = &self.vol {
            let _ = v.SetMasterVolumeLevelScalar(x.clamp(0.0, 1.0), std::ptr::null());
            let _ = v.SetMute(false, std::ptr::null());
        }
    }
    unsafe fn entree() -> Result<IAudioEndpointVolume> {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        e.GetDefaultAudioEndpoint(eCapture, eCommunications)?.Activate(CLSCTX_ALL, None)
    }
    /// Micro par défaut : Some(true) s'il est coupé, None s'il n'y en a pas.
    pub unsafe fn micro(&self) -> Option<bool> { Some(Self::entree().ok()?.GetMute().ok()?.as_bool()) }
    pub unsafe fn micro_bascule(&self) { if let Ok(v) = Self::entree() { if let Ok(m) = v.GetMute() { let _ = v.SetMute(!m.as_bool(), std::ptr::null()); } } }
    pub unsafe fn muet(&self) {
        if let Some(v) = &self.vol { if let Ok(m) = v.GetMute() { let _ = v.SetMute(!m.as_bool(), std::ptr::null()); } }
    }
}

/// `watts` : positif en charge, négatif sur batterie. `temps` : secondes avant 100 % ou avant la panne.
#[derive(Clone, Copy, Default, Debug)]
pub struct Batterie { pub pct: u8, pub secteur: bool, pub charge: bool, pub watts: Option<f32>, pub temps: Option<i64> }
impl Batterie {
    /// None sur un PC fixe. `avant` sert à lisser la consommation.
    pub unsafe fn releve(avant: Option<Batterie>) -> Option<Batterie> {
        use windows::Win32::System::Power::*;
        let a = alimentation().filter(|a| a.batterie)?;
        let mut b = Batterie { pct: a.pct, secteur: a.secteur, ..Default::default() };
        let mut e = SYSTEM_BATTERY_STATE::default();
        let lu = CallNtPowerInformation(SystemBatteryState, None, 0, Some(&mut e as *mut _ as _), std::mem::size_of::<SYSTEM_BATTERY_STATE>() as u32).is_ok();
        if lu && e.BatteryPresent {
            b.charge = e.Charging;
            // débit en milliwatts, négatif quand la batterie se vide ; 0x80000000 = inconnu
            let brut = e.Rate as i32;
            if brut != i32::MIN && brut != 0 {
                let w = brut as f32 / 1000.0;
                // lissé sur une dizaine de secondes, sinon les durées sautent sans arrêt
                let w = match avant { Some(Batterie { watts: Some(a), charge, .. }) if charge == b.charge => a + (w - a) * 0.12, _ => w };
                b.watts = Some(w);
                let (max, reste) = (e.MaxCapacity as f32 / 1000.0, e.RemainingCapacity as f32 / 1000.0);
                if b.charge && w > 0.5 && max > reste { b.temps = Some(((max - reste) / w * 3600.0) as i64); }
                if !b.secteur && w < -0.3 { b.temps = Some((reste / -w * 3600.0) as i64); }
            }
        }
        if b.temps.is_none() && !b.secteur { b.temps = a.reste_s; }
        Some(b)
    }
}
