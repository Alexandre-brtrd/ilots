//! Le sous-processus des fonds : le lancer, le surveiller et lui parler.
use crate::socle::{fichiers::*, formats::*};
use crate::systeme::{nos_fenetres::*, processus::*};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Processus des fonds, pour que les mesures sachent qui compter.
pub static PID: AtomicU32 = AtomicU32::new(0);
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Cout { pub cpu: f32, pub ram: u64, pub images_s: u32, pub pause: u8 }
#[derive(Default)]
pub struct Lien { proc: HANDLE, chutes: Vec<Instant>, avant: Option<(u64, Instant)>, pub cout: Cout, attendu: bool, muet: u32,
    /// Il s'est bloqué : le prochain lancement, et lui seul, décode les vidéos sans la carte graphique.
    prudent: bool }
unsafe fn lui() -> Option<HWND> { FindWindowW(CLASSE_FOND, None).ok().filter(|h| !h.is_invalid()) }
pub unsafe fn envoie(o: usize) { if let Some(h) = lui() {
    // la galerie s'ouvre devant : c'est nous qui avons reçu le clic, on lui cède ce droit
    if o == GALERIE { let _ = AllowSetForegroundWindow(PID.load(Relaxed)); }
    let _ = PostMessageW(Some(h), WM_FOND, WPARAM(o), LPARAM(0)); } }
impl Lien {
    unsafe fn vivant(&self) -> bool { !self.proc.is_invalid() && WaitForSingleObject(self.proc, 0) == WAIT_TIMEOUT }
    /// Démarre le processus s'il ne tourne pas ; sinon lui passe l'ordre.
    pub unsafe fn lance(&mut self, ordre: usize, fichiers: &[String]) {
        if self.vivant() {
            if fichiers.is_empty() { envoie(ordre); return; }
            if let Some(h) = lui() { envoie_chemins(h, ordre, fichiers, 1500); }
            return;
        }
        self.oublie();
        let Ok(e) = std::env::current_exe() else { return };
        let mut c = format!("\"{}\" --fond {} {}", e.display(), std::process::id(), ordre);
        for f in fichiers { c += &format!(" \"{f}\""); }
        self.muet = 0;
        if self.prudent { std::env::set_var("ILOTS_SANS_CARTE", "1"); }
        let r = enfant(&c, PROCESS_CREATION_FLAGS(0));
        if std::mem::take(&mut self.prudent) { std::env::remove_var("ILOTS_SANS_CARTE"); }
        match r {
            Ok((h, pid)) => { self.proc = h; PID.store(pid, Relaxed); self.attendu = true; }
            Err(e) => journal(&format!("fonds animés impossibles à lancer : {e}")),
        }
    }
    unsafe fn oublie(&mut self) {
        if !self.proc.is_invalid() { let _ = CloseHandle(self.proc); }
        self.proc = HANDLE::default();
        PID.store(0, Relaxed);
        self.avant = None;
        self.cout = Cout::default();
    }
    /// Il a donné signe de vie.
    pub fn nouvelles(&mut self, pause: u8, images_s: u32) { self.muet = 0; self.cout.pause = pause; self.cout.images_s = images_s; }
    pub unsafe fn arrete(&mut self) { self.attendu = false; envoie(ARRETE); }
    /// Chaque seconde. Rend false s'il vaut mieux renoncer : le processus tombe à répétition.
    pub unsafe fn veille(&mut self, voulu: bool) -> bool {
        if self.vivant() {
            self.attendu = voulu;
            let (mut a, mut b, mut k, mut u) = Default::default();
            if GetProcessTimes(self.proc, &mut a, &mut b, &mut k, &mut u).is_ok() {
                let n = filetime(k) + filetime(u);
                if let Some((n0, t0)) = self.avant {
                    let nc = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f64;
                    self.cout.cpu = ((n - n0) as f64 / 1e7 / t0.elapsed().as_secs_f64().max(0.1) / nc * 100.0) as f32;
                }
                self.avant = Some((n, Instant::now()));
            }
            use windows::Win32::System::ProcessStatus::*;
            let mut m = PROCESS_MEMORY_COUNTERS_EX { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
            if K32GetProcessMemoryInfo(self.proc, &mut m as *mut _ as _, m.cb).as_bool() {
                self.cout.ram = if m.PrivateUsage > 0 { m.PrivateUsage } else { m.WorkingSetSize } as u64;
            }
            self.muet += 1;
            // il ne répond plus depuis longtemps : on l'arrête, il sera relancé
            if self.muet >= 25 {
                self.muet = 0;
                journal("fonds animés : le processus ne répond plus, relance");
                self.prudent = true;
                let _ = TerminateProcess(self.proc, 1);
            }
            return true;
        }
        let tombe = self.attendu && !self.proc.is_invalid();
        self.oublie();
        if !voulu { return true; }
        if tombe {
            self.chutes.push(Instant::now());
            self.chutes.retain(|t| t.elapsed().as_secs() < 120);
            journal("fonds animés : arrêt imprévu, relance");
            if self.chutes.len() >= 3 { self.chutes.clear(); journal("fonds animés : trop d'arrêts, désactivés"); return false; }
        }
        self.lance(ACTIVE, &[]);
        true
    }
}
