use windows::core::*;
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;

#[derive(Default)]
pub struct Audio { vol: Option<IAudioEndpointVolume>, id: String, liste: Option<IMMDeviceEnumerator> }
impl Audio {
    /// Suit le périphérique par défaut (casque branché, changement de sortie...).
    pub unsafe fn suit(&mut self) {
        let r = (|| -> Result<()> {
            let e = match &self.liste { Some(e) => e.clone(), None => { let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?; self.liste = Some(e.clone()); e } };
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
    /// Micro par défaut : Some(true) s'il est coupé, None s'il n'y en a pas.
    unsafe fn entree() -> Result<IAudioEndpointVolume> {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        e.GetDefaultAudioEndpoint(eCapture, eCommunications)?.Activate(CLSCTX_ALL, None)
    }
    pub unsafe fn micro(&self) -> Option<bool> { Some(Self::entree().ok()?.GetMute().ok()?.as_bool()) }
    pub unsafe fn micro_bascule(&self) { if let Ok(v) = Self::entree() { if let Ok(m) = v.GetMute() { let _ = v.SetMute(!m.as_bool(), std::ptr::null()); } } }
    pub unsafe fn muet(&self) {
        if let Some(v) = &self.vol { if let Ok(m) = v.GetMute() { let _ = v.SetMute(!m.as_bool(), std::ptr::null()); } }
    }
}
