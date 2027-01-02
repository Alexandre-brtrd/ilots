//! L'écran de veille : après un moment d'inactivité, le bureau devient flou et l'heure s'affiche en grand.
//! Une fenêtre par écran pour le fond, qui ne bouge plus, et une par-dessus pour ce qui change.
mod dessin;
mod image;
pub use {dessin::*, image::Source};
use crate::dessin::gfx::*;
use crate::releves::Contexte;
use crate::socle::{config::Repos, formats::*};
use crate::systeme::{animation::*, crochet::touche_tenue, fenetres::{souris, Ecran}, nos_fenetres::*};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const HORLOGES: [&str; 5] = ["Pleine", "Fine", "Empilée", "ASCII", "Cadran"];
pub const DISPOSITIONS: [&str; 3] = ["Centrée", "Latérale", "Épurée"];
pub const FONDS: [&str; 3] = ["Écran flouté", "Fond d'écran", "Dégradé"];
/// Couleurs de l'horloge ; la deuxième se prend dans le fond.
pub const COULEURS: [(&str, Option<[f32; 3]>); 6] = [
    ("Blanc", Some([1.0, 1.0, 1.0])), ("Assortie", None), ("Ambre", Some([1.0, 0.80, 0.50])), ("Glacier", Some([0.62, 0.86, 1.0])),
    ("Sauge", Some([0.70, 0.94, 0.76])), ("Lilas", Some([0.84, 0.76, 1.0])),
];
pub static METRO: Metronome = Metronome::new(WM_REPOS_TIC);
const ENTREE: f32 = 0.9;
const SORTIE: f32 = 0.24;
/// Après l'ouverture, on ne regarde pas encore la souris : elle finit son geste.
const GRACE: Duration = Duration::from_millis(700);

#[derive(Clone, Copy, PartialEq)]
enum Phase { Absent, Entre, Pose, Sort }
struct Plan { ecran: Ecran, fond: Surface, devant: Surface, teinte: [f32; 3], principal: bool }
/// Un fond prêt à poser.
pub struct Fond { pub ecran: Ecran, px: Vec<u8>, teinte: [f32; 3] }
impl Fond {
    pub unsafe fn de(c: &Repos, e: Ecran, anime: bool) -> Fond {
        let s = Source::lit(c, &e, anime);
        let teinte = s.teinte();
        let px = s.floute(c.flou).rend((e.rc.right - e.rc.left).max(0) as usize, (e.rc.bottom - e.rc.top).max(0) as usize, c.sombre);
        Fond { ecran: e, px, teinte }
    }
}
pub struct Veilleuse { l: Vec<Plan>, phase: Phase, debut: Instant, de: f32, alpha: f32, souris: POINT, derniere: u32,
    /// Dernière minute dessinée.
    pub minute: u16,
    /// Essai lancé depuis la page de réglages : elle revient après.
    pub retour: bool,
}
impl Default for Veilleuse {
    fn default() -> Self { Veilleuse { l: vec![], phase: Phase::Absent, debut: Instant::now(), de: 0.0, alpha: 0.0, souris: POINT::default(), derniere: 0, minute: 0, retour: false } }
}
impl Veilleuse {
    pub fn ouverte(&self) -> bool { self.phase != Phase::Absent }
    pub fn contient(&self, h: HWND) -> bool { self.l.iter().any(|p| p.fond.hwnd == h || p.devant.hwnd == h) }
    /// Une fenêtre de fond et une de devant par écran, déjà créées.
    pub unsafe fn ouvre(&mut self, g: &mut Gfx, cx: &Contexte, fonds: Vec<(Fond, HWND, HWND)>, minuteur: Option<(String, String)>) {
        self.l = fonds.into_iter().map(|(f, a, b)| {
            let (w, h) = (f.ecran.rc.right - f.ecran.rc.left, f.ecran.rc.bottom - f.ecran.rc.top);
            let mut fond = Surface::new(a, w, h);
            let p = fond.pixels();
            if p.len() == f.px.len() { p.copy_from_slice(&f.px); }
            Plan { principal: f.ecran.principal, ecran: f.ecran, fond, devant: Surface::new(b, w, h), teinte: f.teinte }
        }).collect();
        if !self.l.iter().any(|p| p.principal) { if let Some(p) = self.l.first_mut() { p.principal = true; } }
        (self.phase, self.debut, self.de, self.alpha) = (Phase::Entre, Instant::now(), 0.0, 0.0);
        (self.souris, self.derniere) = (souris(), dernier_geste().0);
        self.dessine(g, cx, minuteur);
        for p in &self.l {
            p.pose(0.0);
            for h in [p.fond.hwnd, p.devant.hwnd] { au_dessus(h, SWP_SHOWWINDOW); }
        }
        if let Some(p) = self.l.first() { METRO.lance(p.fond.hwnd); SetTimer(Some(p.fond.hwnd), T_VIE, 80, None); }
    }
    pub unsafe fn dessine(&mut self, g: &mut Gfx, cx: &Contexte, minuteur: Option<(String, String)>) {
        self.minute = heure().wMinute;
        for p in &mut self.l {
            let (w, h, k) = page(p.devant.w as f32, p.devant.h as f32);
            g.debut(&p.devant, k);
            dessine(g, cx, w, h, &Scene { teinte: p.teinte, minuteur: minuteur.clone(), seconde: !p.principal });
            g.fin(&mut p.devant);
        }
        if self.phase == Phase::Pose { for p in &self.l { p.devant.montre(p.ecran.rc.left, p.ecran.rc.top, 255); } }
    }
    /// Passe par-dessus ce qui s'est ouvert entre-temps.
    pub unsafe fn devant(&self) { for p in &self.l { au_dessus(p.fond.hwnd, SET_WINDOW_POS_FLAGS(0)); au_dessus(p.devant.hwnd, SET_WINDOW_POS_FLAGS(0)); } }
    /// Une image du fondu. Vrai quand la sortie est finie : il reste à détruire les fenêtres.
    pub unsafe fn tic(&mut self) -> bool {
        METRO.recu();
        let t = self.debut.elapsed().as_secs_f32();
        let vite = if anime() { 1.0 } else { 1000.0 };
        match self.phase {
            Phase::Entre => {
                self.alpha = lissage(t * vite / ENTREE);
                if self.alpha >= 1.0 { self.phase = Phase::Pose; METRO.arrete(); }
            }
            Phase::Sort => {
                self.alpha = self.de * (1.0 - lissage(t * vite / SORTIE));
                if self.alpha <= 0.0 { METRO.arrete(); return true; }
            }
            _ => { METRO.arrete(); return false; }
        }
        for p in &self.l { p.pose(self.alpha); }
        false
    }
    pub unsafe fn sort(&mut self) {
        if !matches!(self.phase, Phase::Entre | Phase::Pose) { return; }
        (self.phase, self.de, self.debut) = (Phase::Sort, self.alpha, Instant::now());
        if let Some(p) = self.l.first() { let _ = KillTimer(Some(p.fond.hwnd), T_VIE); METRO.lance(p.fond.hwnd); }
    }
    /// Vrai si quelqu'un est revenu. `derniere` : instant du dernier geste, donné par Windows.
    pub unsafe fn reveille(&mut self, p: POINT, derniere: u32) -> bool {
        if !matches!(self.phase, Phase::Entre | Phase::Pose) { return false; }
        if self.debut.elapsed() < GRACE { (self.souris, self.derniere) = (p, derniere); return false; }
        if derniere == self.derniere { return false; }
        let d = (p.x - self.souris.x).abs() + (p.y - self.souris.y).abs();
        self.derniere = derniere;
        // un bureau qui tremble déplace la souris d'un ou deux points : ce n'est pas un retour
        d >= 8 || touche_tenue()
    }
    /// Oublie tout et rend les fenêtres à détruire.
    pub fn vide(&mut self) -> Vec<HWND> {
        METRO.arrete();
        self.phase = Phase::Absent;
        self.l.drain(..).flat_map(|p| [p.devant.hwnd, p.fond.hwnd]).collect()
    }
}
impl Plan {
    /// Le fond apparaît d'abord, puis l'heure monte doucement.
    unsafe fn pose(&self, a: f32) {
        let b = lissage((a - 0.35) / 0.65);
        let (x, y) = (self.ecran.rc.left, self.ecran.rc.top);
        self.fond.montre(x, y, (a * 255.0) as u8);
        self.devant.montre(x, y + ((1.0 - b) * 26.0 * self.devant.h as f32 / HAUT) as i32, (b * 255.0) as u8);
    }
}
/// Une appli demande-t-elle de garder l'écran allumé (film, appel vidéo, présentation) ? Windows le sait.
pub unsafe fn ecran_retenu() -> bool {
    use windows::Win32::System::Power::*;
    use windows::Win32::UI::Shell::*;
    let mut e = 0u32;
    let lu = CallNtPowerInformation(SystemExecutionState, None, 0, Some(&mut e as *mut _ as _), 4).is_ok();
    let presente = SHQueryUserNotificationState().is_ok_and(|s| s == QUNS_PRESENTATION_MODE || s == QUNS_RUNNING_D3D_FULL_SCREEN);
    presente || lu && e & ES_DISPLAY_REQUIRED.0 != 0
}
/// Minutes avant que Windows n'éteigne l'écran, selon l'alimentation du moment. None : jamais.
pub unsafe fn ecran_eteint_apres() -> Option<u32> {
    use windows::Win32::System::{Power::*, SystemServices::*};
    let mut p = std::ptr::null_mut();
    if PowerGetActiveScheme(None, &mut p).is_err() || p.is_null() { return None; }
    let mut s = 0u32;
    let (g, v) = (Some(&GUID_VIDEO_SUBGROUP as *const _), Some(&GUID_VIDEO_POWERDOWN_TIMEOUT as *const _));
    let lu = if crate::systeme::processus::sur_pile() { PowerReadDCValueIndex(None, Some(p), g, v, &mut s) == 0 } else { PowerReadACValueIndex(None, Some(p), g, v, &mut s).is_ok() };
    let _ = LocalFree(Some(HLOCAL(p as _)));
    (lu && s > 0).then_some(s / 60)
}
/// Instant du dernier geste, et depuis combien de millisecondes.
pub unsafe fn dernier_geste() -> (u32, u32) {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut i = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    if !GetLastInputInfo(&mut i).as_bool() { return (0, 0); }
    (i.dwTime, GetTickCount().wrapping_sub(i.dwTime))
}
