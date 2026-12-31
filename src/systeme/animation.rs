//! Cadence des images et préférence « Effets d'animation » de Windows.
use super::fenetres::hw;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub struct Metronome { voulu: AtomicBool, tourne: AtomicBool, en_file: AtomicBool, ou: AtomicIsize, msg: u32 }
impl Metronome {
    pub const fn new(msg: u32) -> Metronome {
        Metronome { voulu: AtomicBool::new(false), tourne: AtomicBool::new(false), en_file: AtomicBool::new(false), ou: AtomicIsize::new(0), msg }
    }
    pub fn arrete(&self) { self.voulu.store(false, SeqCst); }
    /// À appeler au début de chaque image : autorise l'envoi de la suivante.
    pub fn recu(&self) { self.en_file.store(false, SeqCst); }
    pub fn lance(&'static self, h: HWND) {
        self.ou.store(h.0 as isize, SeqCst);
        self.voulu.store(true, SeqCst);
        if self.tourne.swap(true, SeqCst) { return; }
        std::thread::spawn(move || loop {
            let t = Instant::now();
            let _ = unsafe { DwmFlush() };
            // sans composition (session distante...), l'attente ne dure rien : on se cadence soi-même
            if t.elapsed() < Duration::from_millis(1) { std::thread::sleep(Duration::from_millis(8)); }
            if !self.voulu.load(SeqCst) {
                self.tourne.store(false, SeqCst);
                if self.voulu.load(SeqCst) && !self.tourne.swap(true, SeqCst) { continue; }
                return;
            }
            if !self.en_file.swap(true, SeqCst) && unsafe {
                PostMessageW(Some(hw(self.ou.load(SeqCst))), self.msg, WPARAM(0), LPARAM(0))
            }.is_err() { self.en_file.store(false, SeqCst); }
        });
    }
}
static ANIME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
/// « Effets d'animation » de Windows : s'ils sont coupés, tout se place d'un coup.
pub fn anime() -> bool { ANIME.load(std::sync::atomic::Ordering::Relaxed) }
pub fn lit_anime() {
    let mut b = windows::core::BOOL(1);
    if unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut b as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))
    }.is_ok() { ANIME.store(b.as_bool(), std::sync::atomic::Ordering::Relaxed); }
}

/// Part vite et se pose doucement.
pub fn sortie_cubique(t: f32) -> f32 { 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3) }
/// Doux au départ comme à l'arrivée.
pub fn lissage(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
