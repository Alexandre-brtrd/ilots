//! Fenêtres d'une appli, avec leur image en direct, et contenu d'un groupe.
use super::activites::{activites, carte, haut, Act};
use super::*;
use crate::systeme::fenetres::hw;
use crate::dessin::pictos::*;
use windows::Win32::UI::WindowsAndMessaging::IsIconic;

/// Activités montrées au plus sous les aperçus.
const ACTIVITES: usize = 3;
/// Fenêtres montrées au plus.
const FENETRES: usize = 5;
/// Case d'une fenêtre : plus il y en a, plus elles sont petites.
fn tuile(n: usize) -> (f32, f32) { if n <= 1 { (300.0, 200.0) } else if n <= 3 { (256.0, 175.0) } else { (220.0, 160.0) } }
fn haut_activites(l: &[(Appli, Act)]) -> f32 { l.iter().map(|x| haut(&x.1) + 6.0).sum() }

pub struct Apercu {
    pub cle: String,
    /// Le plus de fenêtres montrées depuis l'ouverture : la largeur ne rétrécit pas, la fenêtre suivante vient se placer sous la souris.
    pub nb: usize,
    pub acts: Vec<(Appli, Act)>,
    pub cadres: Vec<(isize, R)>,
}
impl Apercu {
    pub fn prepare(&mut self, cx: &Contexte) {
        let a = cx.applis.appli(&self.cle);
        self.acts = a.map(|a| activites(cx, a, None).into_iter().take(ACTIVITES).map(|x| (a.clone(), x)).collect()).unwrap_or_default();
        self.nb = self.nb.max(a.map(|a| a.fens.len().min(FENETRES)).unwrap_or(0));
    }
    /// Il reste quelque chose à montrer.
    pub fn utile(&self, cx: &Contexte) -> bool { cx.applis.appli(&self.cle).is_some_and(|a| !a.fens.is_empty() || (self.nb == 0 && cx.applis.vivante(a))) }
    pub fn taille(&self, _: &Contexte) -> (f32, f32) {
        let h = haut_activites(&self.acts);
        if self.nb == 0 { return (if h > 0.0 { 300.0 } else { 230.0 }, 104.0 + h); }
        let (w, t) = tuile(self.nb);
        (self.nb as f32 * w + 16.0, 8.0 + t + h + 50.0)
    }
    pub unsafe fn dessine(&mut self, toile: &mut Toile<'_, Action>, cx: &Contexte, r: R) {
        self.cadres.clear();
        let Some(a) = cx.applis.appli(&self.cle) else { return };
        let nom = if a.nom.chars().count() > 22 { a.nom.chars().take(21).collect::<String>() + "…" } else { a.nom.clone() };
        let t = if a.fens.len() > 1 { format!("Tout fermer ({})", a.fens.len()) } else { format!("Quitter {nom}") };
        toile.bouton(R::new(r.x + 12.0, r.bottom() - 48.0, r.w - 24.0, 36.0), &t, &QUITTER, false, Action::Quitte(a.cle.clone()));
        if a.fens.is_empty() {
            toile.g.txt(&nom, R::new(r.x + 18.0, r.y + 10.0, r.w - 36.0, 20.0), 13.0, 600, Al::G, bl(0.95));
            toile.g.txt("Tourne en arrière-plan", R::new(r.x + 18.0, r.y + 29.0, r.w - 36.0, 17.0), 11.0, 500, Al::G, bl(0.55));
        }
        let mut y = r.bottom() - 50.0 - haut_activites(&self.acts);
        for (_, x) in &self.acts {
            let c = R::new(r.x + 12.0, y, r.w - 24.0, haut(x));
            if let Some(f) = a.fens.first() { toile.pose(c, Action::Fenetre(f.h)); }
            carte(toile, cx, c, a, x);
            y += c.h + 6.0;
        }
        let (w, h) = tuile(self.nb);
        for (i, f) in a.fens.iter().take(FENETRES).enumerate() { self.fenetre(toile, cx, R::new(r.x + 8.0 + i as f32 * w, r.y + 8.0, w, h), a, f, i == 0); }
    }
    unsafe fn fenetre(&mut self, toile: &mut Toile<'_, Action>, cx: &Contexte, c: R, a: &Appli, f: &Fen, premiere: bool) {
        let s = toile.vise(c);
        if s { toile.g.rr(c, 12.0, bl(0.09)); }
        toile.pose(c, Action::Fenetre(f.h));
        toile.g.txt(&f.titre, R::new(c.x + 12.0, c.y + 6.0, c.w - 50.0, 22.0), 12.0, 500, Al::G, bl(0.88));
        let v = R::new(c.x + 10.0, c.y + 32.0, c.w - 20.0, c.h - 42.0);
        toile.g.rr(v, 8.0, gris(0.0, 0.35));
        // réduite, Windows n'a pas d'image à donner : la pochette du morceau, sinon l'icône
        if IsIconic(hw(f.h)).as_bool() || releves::activites::essai() {
            let media = self.acts.iter().find_map(|x| match &x.1 { Act::Media(m) => Some(m), _ => None }).filter(|m| premiere && m.pochette.is_some());
            if let Some(m) = media { grande_pochette(toile.g, m, v); }
            else { grande_icone(toile, cx, a, v, 44.0, true); }
        }
        self.cadres.push((f.h, v));
        // croix toujours visible, avec une zone de clic plus large que le dessin
        let b = R::new(c.right() - 36.0, c.y, 36.0, 32.0);
        let sb = toile.vise(b);
        let (x, y) = (b.cx() + 1.0, b.cy() + 1.0);
        toile.g.rond(x, y, 11.0, bl(if sb { 0.95 } else if s { 0.16 } else { 0.08 }));
        croix(toile.g, x, y, 3.8, if sb { gris(0.05, 1.0) } else { bl(if s { 0.95 } else { 0.6 }) }, 1.5);
        toile.pose(b, Action::Ferme(f.h));
    }
}
/// Pochette à la place de l'image d'une fenêtre.
pub unsafe fn grande_pochette(g: &mut Gfx, m: &releves::media::Morceau, r: R) {
    let d = (r.h - 14.0).min(r.w - 14.0).max(20.0);
    pochette(g, Some(m), R::new(r.cx() - d / 2.0, r.cy() - d / 2.0, d, d), 10.0, false);
}
/// Icône en couleur à la place de l'image d'une fenêtre ; avec `nom`, le nom de l'appli tant qu'elle n'est pas chargée.
pub unsafe fn grande_icone<T: Clone + PartialEq>(toile: &mut Toile<'_, T>, cx: &Contexte, a: &Appli, v: R, d: f32, nom: bool) {
    match cx.icones.prend(a, (44.0 * toile.ech).round() as i32) {
        Some(i) => toile.g.image(cle_image(&a.cle, i.0.w, true), &i.0, R::new(v.cx() - d / 2.0, v.cy() - d / 2.0, d, d), 0.9),
        None => if nom { toile.g.txt(&a.nom, v, 12.0, 500, Al::C, bl(0.35)); },
    }
}

pub struct Groupe { pub nom: String, pub acts: Vec<(Appli, Act)> }
/// Case d'une appli du groupe.
const CASE: (f32, f32) = (84.0, 78.0);
impl Groupe {
    /// La principale activité de chaque appli. Sons et notifications restent dans l'aperçu de l'appli.
    pub fn prepare(&mut self, cx: &Contexte) {
        let montre = |x: &Act| matches!(x, Act::Media(_) | Act::Appel { .. } | Act::Tel(_) | Act::Avance(..));
        self.acts = cx.applis.membres(&self.nom).into_iter()
            .filter_map(|a| activites(cx, &a, None).into_iter().find(montre).map(|x| (a, x))).take(ACTIVITES).collect();
    }
    pub fn taille(&self, cx: &Contexte) -> (f32, f32) {
        let n = cx.applis.membres(&self.nom).len().max(1);
        let c = colonnes(n);
        let h = haut_activites(&self.acts);
        let w = c as f32 * CASE.0 + 20.0;
        (if h > 0.0 { w.max(300.0) } else { w }, n.div_ceil(c) as f32 * CASE.1 + 42.0 + if h > 0.0 { h + 4.0 } else { 0.0 })
    }
    pub unsafe fn dessine(&self, toile: &mut Toile<'_, Action>, cx: &Contexte, r: R) {
        let l = cx.applis.membres(&self.nom);
        let n = colonnes(l.len()).max(1);
        toile.g.txt(&self.nom, R::new(r.x + 18.0, r.y + 8.0, r.w - 36.0, 24.0), 12.5, 600, Al::G, bl(0.75));
        // ce qui se passe dans le groupe, sous les icônes
        let mut y = r.y + 34.0 + l.len().div_ceil(n) as f32 * CASE.1 + 4.0;
        for (a, x) in &self.acts {
            let c = R::new(r.x + 12.0, y, r.w - 24.0, haut(x));
            toile.pose(c, Action::Clic(Zone::Epinglee(a.cle.clone())));
            carte(toile, cx, c, a, x);
            y += c.h + 6.0;
        }
        let x0 = r.x + (r.w - 20.0 - n as f32 * CASE.0) / 2.0 + 10.0;
        for (i, a) in l.iter().enumerate() {
            let c = R::new(x0 + (i % n) as f32 * CASE.0, r.y + 34.0 + (i / n) as f32 * CASE.1, CASE.0, CASE.1 - 2.0);
            let vivante = cx.applis.vivante(a);
            let s = tuile_appli(toile, cx, a, c, &GRILLE, vivante);
            toile.pose(c, Action::Clic(Zone::Epinglee(a.cle.clone())));
            // appli en cours : une croix pour la quitter, visible quand on passe dessus
            if s && vivante {
                let b = R::new(c.right() - 28.0, c.y, 28.0, 28.0);
                let sb = toile.vise(b);
                toile.g.rond(b.cx(), b.cy(), if sb { 10.0 } else { 9.0 }, bl(if sb { 1.0 } else { 0.72 }));
                croix(toile.g, b.cx(), b.cy(), 3.2, gris(0.05, 1.0), 1.5);
                toile.pose(b, Action::Quitte(a.cle.clone()));
            }
        }
    }
}
