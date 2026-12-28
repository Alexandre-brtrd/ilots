//! Une image par rafraîchissement de l'écran, seulement pendant une animation.
use crate::applis::hw;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

pub struct Metronome { voulu: AtomicBool, tourne: AtomicBool, en_file: AtomicBool, ou: AtomicIsize, msg: u32 }
impl Metronome {
    pub const fn new(msg: u32) -> Metronome { Metronome { voulu: AtomicBool::new(false), tourne: AtomicBool::new(false), en_file: AtomicBool::new(false), ou: AtomicIsize::new(0), msg } }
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
            if !self.en_file.swap(true, SeqCst) && unsafe { PostMessageW(Some(hw(self.ou.load(SeqCst))), self.msg, WPARAM(0), LPARAM(0)) }.is_err() { self.en_file.store(false, SeqCst); }
        });
    }
}
