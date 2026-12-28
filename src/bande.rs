//! Passages en douceur : la bande opaque sous la barre quand une fenêtre est agrandie, et la barre elle-même avant et après le plein écran.
use crate::gfx::Surface;
use crate::metronome::Metronome;
use crate::ui::*;
use std::time::Instant;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WM_BANDE: u32 = WM_APP + 23;
pub const T_TEINTE: usize = 4;
pub static METRO: Metronome = Metronome::new(WM_BANDE);

#[derive(Default)]
pub struct Bande {
    /// Barre seule, sans la bande : elle ressert à chaque image de l'animation.
    net: Vec<u8>, teinte: [f32; 3], part: f32, opacite: f32, der: Option<Instant>,
    /// Fenêtre agrandie suivie, et moment où elle l'est devenue.
    suivie: Option<(isize, Instant)>,
    /// Dernière lecture de l'écran, et fenêtre active à ce moment.
    lue: Option<(isize, Instant)>,
}
impl Bande {
    pub fn memorise(&mut self, s: &mut Surface) { self.net.clear(); self.net.extend_from_slice(s.pixels()); }
    pub fn oublie(&mut self) { *self = Bande { opacite: self.opacite, ..Default::default() }; }
    pub fn impose(&mut self, f: Option<(u8, u8, u8)>) { self.opacite = 1.0; self.part = if f.is_some() { 1.0 } else { 0.0 }; if let Some(f) = f { self.teinte = reel(f); } }
    /// Windows met un instant à agrandir la fenêtre : avant, l'écran montre encore ce qu'il y avait dessous.
    pub fn prete(&mut self, h: isize) -> bool {
        match self.suivie { Some((x, t)) if x == h => t.elapsed().as_millis() >= 170, _ => { self.suivie = Some((h, Instant::now())); self.lue = None; false } }
    }
    pub fn note(&mut self, actif: isize) { self.lue = Some((actif, Instant::now())); }
    pub fn perimee(&self, actif: isize) -> bool { self.age() < 2500 || self.lue.map(|l| l.0 != actif || l.1.elapsed().as_millis() > 2900).unwrap_or(true) }
    pub fn lache(&mut self) { self.suivie = None; }
    pub fn age(&self) -> u128 { self.suivie.map(|s| s.1.elapsed().as_millis()).unwrap_or(u128::MAX) }
}
fn reel(c: (u8, u8, u8)) -> [f32; 3] { [c.0 as f32, c.1 as f32, c.2 as f32] }
fn doux(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
/// Couleur unie sous la barre, à partir de la ligne `y0`. Elle descend depuis le bord de la fenêtre, avec un dégradé pour front.
fn compose(net: &[u8], s: &mut Surface, y0: i32, c: [f32; 3], part: f32) {
    let (l, h) = (s.w as usize * 4, s.h);
    let px = s.pixels();
    if net.len() != px.len() { return; }
    px.copy_from_slice(net);
    if part <= 0.0 { return; }
    let n = (h - y0).max(1) as f32;
    for y in y0.max(0)..h {
        let d = (y - y0) as f32 / n;
        let a = (doux(doux(part) * 1.9 - d * 0.9) * 255.0 + 0.5) as u32;
        if a == 0 { continue; }
        // couleur prémultipliée par son opacité, posée sous ce qui est déjà dessiné
        let k = [c[2], c[1], c[0], 255.0].map(|v| (v * a as f32 / 255.0 + 0.5) as u32);
        for p in px[y as usize * l..(y as usize + 1) * l].chunks_exact_mut(4) {
            let q = 255 - p[3] as u32;
            if q == 0 { continue; }
            for (d, k) in p.iter_mut().zip(k) { *d = (*d as u32 + (k * q + 127) / 255).min(255) as u8; }
        }
    }
}
impl Ui {
    /// Montre la barre telle qu'elle est à cet instant de l'animation.
    pub unsafe fn pose_barre(&mut self, n: usize) {
        let res = (self.cfg.hauteur + MARGE * 1.5) * self.barres[n].ech;
        let b = &mut self.barres[n];
        let Some(s) = b.s.as_mut() else { return };
        let y0 = s.h - res.round() as i32;
        compose(&b.bande.net, s, y0, b.bande.teinte, b.bande.part);
        s.montre(b.x, b.y, (b.bande.opacite * 255.0) as u8);
    }
    /// À appeler quand la teinte voulue ou la visibilité d'une barre a changé.
    pub unsafe fn lance_bande(&mut self) {
        let mut bouge = false;
        for b in &mut self.barres {
            if fini(b) { b.bande.der = None; continue; }
            if b.bande.der.is_none() { b.bande.der = Some(Instant::now()); }
            bouge = true;
        }
        if bouge { if let Some(b) = self.barres.first() { METRO.lance(b.hwnd); } }
    }
    pub unsafe fn tic_bande(&mut self) {
        METRO.recu();
        let mut bouge = false;
        for n in 0..self.barres.len() {
            let b = &mut self.barres[n];
            let Some(t) = b.bande.der else { continue };
            let dt = if crate::util::anime() { t.elapsed().as_secs_f32().min(0.05) } else { 9.0 };
            let q = &mut b.bande;
            q.der = Some(Instant::now());
            let vers = |v: f32, but: f32, d: f32| if v < but { (v + dt / d).min(but) } else { (v - dt / d).max(but) };
            if let Some(f) = b.fond {
                let f = reel(f);
                if q.part <= 0.0 { q.teinte = f; }
                let k = 1.0 - (-dt / 0.07).exp();
                for i in 0..3 { q.teinte[i] += (f[i] - q.teinte[i]) * k; if (f[i] - q.teinte[i]).abs() < 0.6 { q.teinte[i] = f[i]; } }
                q.part = vers(q.part, 1.0, 0.28);
            } else { q.part = vers(q.part, 0.0, 0.24); }
            q.opacite = vers(q.opacite, if b.visible { 1.0 } else { 0.0 }, if b.visible { 0.22 } else { 0.14 });
            let f = fini(b);
            if f { b.bande.der = None; } else { bouge = true; }
            let cache = f && !b.visible;
            let h = b.hwnd;
            self.pose_barre(n);
            if cache { let _ = ShowWindow(h, SW_HIDE); }
        }
        if !bouge { METRO.arrete(); }
    }
    /// Programme un second regard sur la couleur, une fois l'agrandissement terminé.
    pub unsafe fn relance_teinte(&self, h: HWND, ms: u32) { SetTimer(Some(h), T_TEINTE, ms, None); }
}
fn fini(b: &Barre) -> bool {
    let q = &b.bande;
    (match b.fond { Some(f) => q.part >= 1.0 && q.teinte == reel(f), None => q.part <= 0.0 }) && q.opacite == if b.visible { 1.0 } else { 0.0 }
}
