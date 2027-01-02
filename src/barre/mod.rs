//! Une barre par écran : ses zones, sa place, et ses passages en douceur (bande opaque sous une fenêtre agrandie, fondu avant et après le plein écran).
mod dessin;
use crate::systeme::{animation::*, fenetres::*, nos_fenetres::*};
use crate::applis::*;
use crate::dessin::{controles::*, gfx::*};
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Ce qu'on trouve sur la barre, et le menu que chacun ouvre. `Reglages` et `Repos` ne sont que des pages.
#[derive(Clone, PartialEq, Debug)]
pub enum Zone {
    Demarrer, Recherche, Ajouter, Epinglee(String), Ouverte(String), Groupe(String),
    Perf, Ia, Musique, Presse, Cachees, Reseau, Son, Batterie, Heure, Controle, Reglages, Repos,
}
/// Icône en cours de déplacement. `cle` : appli, ou « g:nom » pour un groupe entier. `actif` : la souris a bougé, ce n'est plus un clic.
#[derive(Clone, Debug)]
pub struct Prise { pub barre: usize, pub cle: String, pub x0: i32, pub actif: bool }
/// Ce qui dépend de la souris : élément éclairé, icône déplacée et position du curseur à l'écran.
pub struct Vise<'a> { pub sur: Option<Zone>, pub prise: Option<&'a Prise>, pub souris: (i32, i32) }

pub struct Barre {
    pub hwnd: HWND, pub s: Option<Surface>,
    /// Identifiant de l'écran, son rectangle et son échelle.
    pub ecran: isize, pub rc: RECT, pub ech: f32,
    /// Hauteur des îlots à l'installation : un réglage changé depuis attend la suivante.
    hauteur: f32,
    pub x: i32, pub y: i32,
    pub zones: Zones<Zone>,
    pub visible: bool,
    /// Couleur voulue sous la barre, quand une fenêtre agrandie la touche.
    pub teinte: Option<(u8, u8, u8)>,
    pub bande: Bande,
    /// Résumé de ce qui est dessiné ; 0 : à redessiner.
    pub empreinte: u64,
}
impl Barre {
    pub fn neuve(hwnd: HWND) -> Barre {
        Barre {
            hwnd, s: None, ecran: 0, rc: RECT::default(), ech: 0.0, hauteur: 0.0, x: 0, y: 0, zones: Default::default(), visible: false, teinte: None,
            bande: Default::default(), empreinte: 0
        }
    }
    /// S'installe sur un écran. Ne refait rien si elle y est déjà.
    pub unsafe fn installe(&mut self, e: &Ecran, hauteur: f32) {
        self.ecran = e.id;
        if self.rc == e.rc && self.ech == e.ech && self.s.is_some() { return; }
        (self.rc, self.ech, self.hauteur, self.empreinte) = (e.rc, e.ech, hauteur, 0);
        let h = ((hauteur + OMBRE + MARGE) * e.ech).round() as i32;
        (self.x, self.y) = (e.rc.left, e.rc.bottom - h);
        self.s = Some(Surface::new(self.hwnd, e.rc.right - e.rc.left, h));
    }
    /// Élément sous ce point de l'écran.
    pub fn zone_a(&self, p: POINT) -> Option<Zone> {
        if !self.visible || self.ech <= 0.0 || p.y < self.y || !dedans(&self.rc, p) { return None; }
        // le bord de l'écran compte aussi : viser le coin en bas à gauche ouvre Démarrer
        let y = ((p.y - self.y) as f32 / self.ech).min(OMBRE + self.hauteur - 1.0);
        self.zones.sous(((p.x - self.x) as f32 / self.ech, y)).map(|z| z.1)
    }
    /// Hauteur réservée en bas de l'écran, en pixels réels : les fenêtres agrandies s'arrêtent au-dessus.
    pub fn hauteur_reservee(&self) -> i32 { ((self.hauteur + MARGE * 1.5) * self.ech).round() as i32 }
    /// Place libre au-dessus de la barre, en pixels à 100 %.
    pub fn haut_libre(&self) -> f32 { (self.y - self.rc.top) as f32 / self.ech }
    /// Cases qu'on peut déplacer, avec leur clé.
    fn cases(&self) -> Vec<(R, String)> {
        self.zones.0.iter().filter_map(|(r, z)| match z {
            Zone::Epinglee(c) => Some((*r, c.clone())), Zone::Groupe(g) => Some((*r, cle_groupe(g))), _ => None
        }).collect()
    }
    /// Où tomberait l'icône déplacée ; None si on l'a sortie de la barre.
    pub fn cible(&self, p: &Prise, souris: (i32, i32)) -> Option<Cible> {
        let (x, y) = ((souris.0 - self.x) as f32 / self.ech, (souris.1 - self.y) as f32 / self.ech);
        if !p.actif || y < -60.0 { return None; }
        let l = self.cases();
        let (Some(a), Some(f)) = (l.first(), l.last()) else { return Some(Cible::Insere(0)) };
        if x < a.0.x - 60.0 || x > f.0.right() + 60.0 { return None; }
        if x < a.0.x { return Some(Cible::Insere(0)); }
        let Some((i, (r, c))) = l.iter().enumerate().find(|(_, c)| x < c.0.right()) else { return Some(Cible::Insere(l.len())) };
        let q = (x - r.x) / r.w;
        // au milieu d'une autre icône : on groupe ; sur les bords : on insère
        if (0.28..0.72).contains(&q) && *c != p.cle && !p.cle.starts_with("g:") { return Some(Cible::Groupe(c.clone())); }
        Some(Cible::Insere(if q < 0.5 { i } else { i + 1 }))
    }
    /// Montre la barre telle qu'elle est à cet instant de l'animation.
    pub unsafe fn pose(&mut self) {
        let reservee = self.hauteur_reservee();
        let Some(s) = self.s.as_mut() else { return };
        let y0 = s.h - reservee;
        compose(&self.bande.net, s, y0, self.bande.teinte, self.bande.part);
        s.montre(self.x, self.y, (self.bande.opacite * 255.0) as u8);
    }
    /// La bande et le fondu sont arrivés où ils devaient.
    fn posee(&self) -> bool {
        let q = &self.bande;
        let teinte = match self.teinte { Some(f) => q.part >= 1.0 && q.teinte == reel(f), None => q.part <= 0.0 };
        teinte && q.opacite == if self.visible { 1.0 } else { 0.0 }
    }
}

// ---- passages en douceur ----
pub static METRO: Metronome = Metronome::new(WM_BANDE);

#[derive(Default)]
pub struct Bande {
    /// Barre seule, sans la bande : elle ressert à chaque image de l'animation.
    net: Vec<u8>,
    teinte: [f32; 3], part: f32, opacite: f32, der: Option<Instant>,
    /// Fenêtre agrandie suivie, et moment où elle l'est devenue.
    suivie: Option<(isize, Instant)>,
    /// Dernière lecture de l'écran, et fenêtre active à ce moment.
    lue: Option<(isize, Instant)>,
}
impl Bande {
    fn memorise(&mut self, s: &mut Surface) { self.net.clear(); self.net.extend_from_slice(s.pixels()); }
    pub fn oublie(&mut self) { *self = Bande { opacite: self.opacite, ..Default::default() }; }
    /// Essais : place tout d'un coup.
    pub fn impose(&mut self, f: Option<(u8, u8, u8)>) {
        self.opacite = 1.0;
        self.part = if f.is_some() { 1.0 } else { 0.0 };
        if let Some(f) = f { self.teinte = reel(f); }
    }
    /// Windows met un instant à agrandir la fenêtre : avant, l'écran montre encore ce qu'il y avait dessous.
    pub fn prete(&mut self, h: isize) -> bool {
        match self.suivie {
            Some((x, t)) if x == h => t.elapsed().as_millis() >= 170,
            _ => { self.suivie = Some((h, Instant::now())); self.lue = None; false }
        }
    }
    pub fn note(&mut self, actif: isize) { self.lue = Some((actif, Instant::now())); }
    pub fn perimee(&self, actif: isize) -> bool { self.age() < 2500 || self.lue.is_none_or(|l| l.0 != actif || l.1.elapsed().as_millis() > 2900) }
    pub fn lache(&mut self) { self.suivie = None; }
    pub fn age(&self) -> u128 { self.suivie.map(|s| s.1.elapsed().as_millis()).unwrap_or(u128::MAX) }
}
fn reel(c: (u8, u8, u8)) -> [f32; 3] { [c.0 as f32, c.1 as f32, c.2 as f32] }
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
        let a = (lissage(lissage(part) * 1.9 - d * 0.9) * 255.0 + 0.5) as u32;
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
/// À appeler quand la teinte voulue ou la visibilité d'une barre a changé.
pub unsafe fn lance(l: &mut [Barre]) {
    let mut bouge = false;
    for b in l.iter_mut() {
        if b.posee() { b.bande.der = None; continue; }
        b.bande.der.get_or_insert_with(Instant::now);
        bouge = true;
    }
    // une seule fenêtre reçoit la cadence, pour toutes les barres
    if bouge { if let Some(b) = l.first() { METRO.lance(b.hwnd); } }
}
/// Une image des passages en cours.
pub unsafe fn tic(l: &mut [Barre]) {
    METRO.recu();
    let mut bouge = false;
    for b in l {
        let Some(t) = b.bande.der else { continue };
        let dt = if anime() { t.elapsed().as_secs_f32().min(0.05) } else { 9.0 };
        let q = &mut b.bande;
        q.der = Some(Instant::now());
        let vers = |v: f32, but: f32, d: f32| if v < but { (v + dt / d).min(but) } else { (v - dt / d).max(but) };
        if let Some(f) = b.teinte {
            let f = reel(f);
            if q.part <= 0.0 { q.teinte = f; }
            let k = 1.0 - (-dt / 0.07).exp();
            for (t, f) in q.teinte.iter_mut().zip(f) { *t += (f - *t) * k; if (f - *t).abs() < 0.6 { *t = f; } }
            q.part = vers(q.part, 1.0, 0.28);
        } else { q.part = vers(q.part, 0.0, 0.24); }
        q.opacite = if b.visible { vers(q.opacite, 1.0, 0.22) } else { vers(q.opacite, 0.0, 0.14) };
        let fini = b.posee();
        if fini { b.bande.der = None; } else { bouge = true; }
        b.pose();
        // une fois transparente, elle est vraiment cachée
        if fini && !b.visible { let _ = ShowWindow(b.hwnd, SW_HIDE); }
    }
    if !bouge { METRO.arrete(); }
}
