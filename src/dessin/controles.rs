//! Contrôles partagés par la barre, les menus, l'île et la galerie : zones cliquables, boutons, interrupteurs, glissières.
use super::gfx::*;
use crate::socle::formats::*;
use crate::applis::{Appli, Paire};
use crate::releves::Contexte;

/// Marge transparente autour des îlots et des menus, pour l'ombre.
pub const OMBRE: f32 = 8.0;
/// Place entre les îlots et le bord de l'écran.
pub const MARGE: f32 = 8.0;

// ---- zones cliquables ----
/// Rectangles posés pendant le dessin, et ce que chacun fait. La dernière zone posée passe devant.
pub struct Zones<T>(pub Vec<(R, T)>);
impl<T> Default for Zones<T> { fn default() -> Self { Zones(vec![]) } }
impl<T: Clone + PartialEq> Zones<T> {
    pub fn vide(&mut self) { self.0.clear(); }
    pub fn pose(&mut self, r: R, a: T) { self.0.push((r, a)); }
    pub fn sous(&self, p: (f32, f32)) -> Option<(R, T)> { self.0.iter().rev().find(|z| z.0.has(p.0, p.1)).cloned() }
    /// Rang de la zone visée, plus un ; 0 s'il n'y en a pas.
    pub fn rang(&self, p: (f32, f32)) -> usize { self.0.iter().rposition(|z| z.0.has(p.0, p.1)).map(|i| i + 1).unwrap_or(0) }
    pub fn place(&self, a: &T) -> Option<R> { self.0.iter().find(|z| &z.1 == a).map(|z| z.0) }
}
/// Ce qu'une vue reçoit pour se dessiner : la surface, ses zones, et où se trouve la souris.
pub struct Toile<'a, T> {
    pub g: &'a mut Gfx, pub zones: &'a mut Zones<T>,
    /// Souris, dans le repère du dessin.
    pub p: (f32, f32),
    /// Pixels réels pour un pixel de dessin.
    pub ech: f32,
    /// Curseur qu'on est en train de glisser.
    pub tire: Option<&'a T>,
}
impl<T: Clone + PartialEq> Toile<'_, T> {
    pub fn vise(&self, r: R) -> bool { r.has(self.p.0, self.p.1) }
    pub fn tire(&self, a: &T) -> bool { self.tire == Some(a) }
    pub fn pose(&mut self, r: R, a: T) { self.zones.pose(r, a); }
    pub unsafe fn bouton(&mut self, r: R, t: &str, st: &StyleBouton, actif: bool, a: T) {
        let v = self.vise(r);
        peint_bouton(self.g, r, t, st, actif, v);
        self.pose(r, a);
    }
    /// Icône d'une appli, chargée à la taille exacte de `r` sur cet écran.
    pub unsafe fn icone(&mut self, cx: &Contexte, a: &Appli, r: R, vive: bool, alpha: f32) {
        let i = cx.icones.prend(a, (r.w * self.ech).round() as i32);
        peint_icone(self.g, cx.cfg.icones_noir_et_blanc && !vive, i.as_ref(), &a.cle, &a.nom, r, alpha);
    }
}
/// Avancement de `x` dans `r`, de 0 à 1.
pub fn part(r: R, x: f32) -> f32 { ((x - r.x) / r.w).clamp(0.0, 1.0) }

// ---- boutons ----
/// `rayon` : 0 pour des bouts ronds. `fonds` : opacité quand il est actif et visé, actif, visé, au repos.
/// Au-delà de 0,5, le fond est clair et le texte devient noir : gris `noir`, sinon blanc `clair`.
pub struct StyleBouton { pub rayon: f32, pub taille: f32, pub fonds: [f32; 4], pub clair: f32, pub noir: f32 }
/// Boutons de l'île.
pub const ILE: StyleBouton = StyleBouton { rayon: 0.0, taille: 11.5, fonds: [1.0, 0.92, 0.26, 0.13], clair: 0.92, noir: 0.04 };
/// Interrupteurs du panneau de contrôle : pleins quand ils sont allumés.
pub const TUILE: StyleBouton = StyleBouton { rayon: 11.0, taille: 12.0, fonds: [1.0, 0.92, 0.18, 0.09], clair: 0.85, noir: 0.04 };
/// Durées et commandes du minuteur : elles s'éclairent franchement au survol.
pub const MINUTEUR: StyleBouton = StyleBouton { rayon: 0.0, taille: 12.0, fonds: [0.95, 0.13, 0.95, 0.13], clair: 0.92, noir: 0.04 };
/// Puces de la galerie.
pub const PUCE: StyleBouton = StyleBouton { rayon: 0.0, taille: 11.5, fonds: [1.0, 0.92, 0.22, 0.10], clair: 0.90, noir: 0.04 };
/// Petits boutons du menu réseau : blancs quand ils sont prêts.
pub const PASTILLE: StyleBouton = StyleBouton { rayon: 0.0, taille: 11.0, fonds: [0.92, 0.92, 0.12, 0.12], clair: 0.85, noir: 0.05 };
/// « Toutes les applis », « Récents ».
pub const LIEN: StyleBouton = StyleBouton { rayon: 9.0, taille: 12.0, fonds: [0.20, 0.09, 0.20, 0.09], clair: 0.92, noir: 0.05 };
/// Bouton sur toute la largeur d'un menu.
pub const LARGE: StyleBouton = StyleBouton { rayon: 12.0, taille: 12.5, fonds: [0.18, 0.09, 0.18, 0.09], clair: 0.95, noir: 0.05 };
/// Le même, quand il va fermer des applis.
pub const FORT: StyleBouton = StyleBouton { rayon: 12.0, taille: 12.5, fonds: [1.0, 0.90, 0.06, 0.06], clair: 0.50, noir: 0.05 };
/// « Quitter », « Tout fermer ».
pub const QUITTER: StyleBouton = StyleBouton { rayon: 11.0, taille: 12.5, fonds: [0.92, 0.09, 0.92, 0.09], clair: 0.92, noir: 0.05 };
pub const EFFACER: StyleBouton = StyleBouton { rayon: 9.0, taille: 11.5, fonds: [0.20, 0.08, 0.20, 0.08], clair: 0.88, noir: 0.05 };
pub const FICHIER: StyleBouton = StyleBouton { rayon: 11.0, taille: 12.0, fonds: [0.18, 0.08, 0.18, 0.08], clair: 0.90, noir: 0.05 };
pub unsafe fn peint_bouton(g: &mut Gfx, r: R, t: &str, st: &StyleBouton, actif: bool, vise: bool) {
    let f = st.fonds[match (actif, vise) { (true, true) => 0, (true, false) => 1, (false, true) => 2, _ => 3 }];
    g.rr(r, if st.rayon > 0.0 { st.rayon } else { r.h / 2.0 }, bl(f));
    if !t.is_empty() { g.txt(t, r, st.taille, 600, Al::C, if f > 0.5 { gris(st.noir, 1.0) } else { bl(st.clair) }); }
}

// ---- interrupteurs ----
/// Opacité allumé et éteint, rayon de la bille, gris de la bille allumée, blanc de la bille éteinte.
pub struct StyleInter { pub marche: f32, pub arret: f32, pub bille: f32, pub noir: f32, pub clair: f32 }
pub const INTER_VOLET: StyleInter = StyleInter { marche: 0.92, arret: 0.18, bille: 7.0, noir: 0.05, clair: 0.90 };
pub const INTER_ILE: StyleInter = StyleInter { marche: 0.94, arret: 0.20, bille: 8.0, noir: 0.04, clair: 0.92 };
pub const INTER_PAGE: StyleInter = StyleInter { marche: 0.95, arret: 0.20, bille: 7.0, noir: 0.05, clair: 0.92 };
pub const INTER_GALERIE: StyleInter = StyleInter { marche: 0.94, arret: 0.18, bille: 8.5, noir: 0.05, clair: 0.90 };
/// La zone cliquable, souvent plus large, reste à poser.
pub unsafe fn interrupteur(g: &Gfx, r: R, on: bool, st: &StyleInter) {
    let ray = r.h / 2.0;
    g.rr(r, ray, bl(if on { st.marche } else { st.arret }));
    g.rond(if on { r.right() - ray } else { r.x + ray }, r.cy(), st.bille, if on { gris(st.noir, 1.0) } else { bl(st.clair) });
}

// ---- barres ----
/// Réglage à glisser : trait fin, qui s'épaissit et montre sa poignée quand on le vise.
pub unsafe fn glissiere(g: &Gfx, r: R, v: f32, vise: bool, actif: bool) {
    let e = if vise { 7.0 } else { 5.0 };
    let b = R::new(r.x, r.cy() - e / 2.0, r.w, e);
    let x = b.x + b.w * v.clamp(0.0, 1.0);
    g.rr(b, e / 2.0, bl(0.16));
    if v > 0.0 { g.rr(R::new(b.x, b.y, (x - b.x).max(e), e), e / 2.0, bl(if actif { 0.95 } else { 0.4 })); }
    if vise { g.rond(x, r.cy(), 9.5, gris(0.0, 0.35)); g.rond(x, r.cy(), 8.0, bl(1.0)); }
}
/// Barre fine sans poignée : `part` de 0 à 1, opacité du fond et de ce qui est rempli.
pub unsafe fn avancement(g: &Gfx, r: R, part: f32, fond: f32, plein: f32) {
    g.rr(r, r.h / 2.0, bl(fond));
    if part > 0.0 { g.rr(R::new(r.x, r.y, (r.w * part.min(1.0)).max(r.h), r.h), r.h / 2.0, bl(plein)); }
}
/// Jauge d'une mesure, en pour cent. Au-delà de 90 %, elle s'épaissit : l'alerte se voit sans couleur.
pub unsafe fn jauge(g: &Gfx, r: R, v: f32) {
    g.rr(r, r.h / 2.0, bl(0.15));
    let w = r.w * (v / 100.0).clamp(0.0, 1.0);
    if v >= 90.0 { let q = R::new(r.x, r.y - 1.0, w, r.h + 2.0); g.rr(q, q.h / 2.0, bl(1.0)); }
    else if v > 0.5 { g.rr(R::new(r.x, r.y, w.max(r.h), r.h), r.h / 2.0, bl(0.88)); }
}
/// Ascenseur : `piste` fait la hauteur visible. Rien si tout tient. `mini` : hauteur minimale du curseur.
pub unsafe fn ascenseur(g: &Gfx, piste: R, debut: f32, visibles: f32, total: f32, mini: f32, alpha: f32) {
    if total <= visibles { return; }
    g.rr(R::new(piste.x, piste.y + piste.h * debut / total, piste.w, (piste.h * visibles / total).max(mini)), 1.5, bl(alpha));
}

// ---- icônes d'applis ----
/// Clé du cache d'images. La taille en fait partie : deux écrans d'échelles différentes ont chacun la leur.
pub fn cle_image(cle: &str, taille: u32, couleur: bool) -> u64 { graine(&format!("{cle}{taille}")) & !1 | couleur as u64 }
/// Icône, ou la première lettre du nom tant qu'elle n'est pas chargée.
pub unsafe fn peint_icone(g: &mut Gfx, nb: bool, i: Option<&Paire>, cle: &str, nom: &str, r: R, a: f32) {
    match i {
        Some(p) => { let i = if nb { &p.1 } else { &p.0 }; g.image(cle_image(cle, i.w, !nb), i, r, a); }
        None => {
            g.rr(r, r.w * 0.28, bl(0.14));
            g.txt(&nom.chars().next().unwrap_or('?').to_uppercase().to_string(), r, r.h * 0.55, 600, Al::C, bl(0.9 * a));
        }
    }
}

pub fn degres(cx: &Contexte, c: f64) -> String {
    let v = if cx.cfg.fahrenheit { c * 1.8 + 32.0 } else { c }.round();
    format!("{}°", if v == 0.0 { 0.0 } else { v }).replace('-', "\u{2212}")
}

// ---- saisie ----
/// Texte en cours de frappe. Entrée et Échap restent à l'appelant.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Saisie { pub texte: String, pub max: usize }
impl Saisie {
    pub fn neuve(max: usize) -> Saisie { Saisie { texte: String::new(), max } }
    /// Vrai si le texte a changé.
    pub fn tape(&mut self, c: char) -> bool {
        match c {
            '\u{8}' => self.texte.pop().is_some(),
            c if c.is_control() || self.texte.chars().count() >= self.max => false,
            c => { self.texte.push(c); true }
        }
    }
    pub fn vide(&self) -> bool { self.texte.is_empty() }
}
