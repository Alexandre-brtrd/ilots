//! Page de l'écran de veille : un aperçu fidèle, et tout ce qui se règle.
use super::*;
use crate::repos::{dessine as scene, page, Scene, Source, COULEURS, DISPOSITIONS, FONDS, HORLOGES};
use crate::socle::{config::{Config, Repos}, formats::graine};
use crate::systeme::image::{arrondie, Img};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Choix { Bascule(usize), Horloge(u8), Disposition(u8), Couleur(u8), Fond(u8), Curseur(usize), Voir }
/// `actif` n'a pas de ligne : c'est l'interrupteur du titre.
type Champ = fn(&mut Repos) -> &mut bool;
const MONTRE: [(&str, Champ); 10] = [
    ("Date", |r| &mut r.date), ("Secondes", |r| &mut r.secondes), ("Météo", |r| &mut r.meteo), ("Calendrier", |r| &mut r.calendrier),
    ("Notifications", |r| &mut r.notifs), ("Leur contenu", |r| &mut r.contenu), ("Musique", |r| &mut r.musique), ("Batterie", |r| &mut r.batterie),
    ("Minuteur", |r| &mut r.minuteur), ("Format 12 h", |r| &mut r.douze),
];
type Curseur = (&'static str, f32, f32, f32, fn(&mut Repos) -> &mut f32, fn(f32) -> String);
/// Titre, bornes, pas, champ et texte.
const CURSEURS: [Curseur; 4] = [
    ("Attente avant la veille", 1.0, 30.0, 1.0, |r| &mut r.attente_min, |v| format!("{v:.0} min")),
    ("Flou", 0.1, 1.0, 0.05, |r| &mut r.flou, |v| format!("{:.0} %", v * 100.0)),
    ("Assombrir le fond", 0.0, 0.9, 0.05, |r| &mut r.sombre, |v| format!("{:.0} %", v * 100.0)),
    ("Taille de l'horloge", 0.6, 1.5, 0.05, |r| &mut r.taille, |v| format!("{:.0} %", v * 100.0)),
];
pub fn applique(c: &mut Config, x: Choix) {
    let r = &mut c.repos;
    match x {
        Choix::Bascule(i) => if let Some(m) = MONTRE.get(i) { let v = (m.1)(r); *v = !*v; } else { r.actif = !r.actif; },
        Choix::Horloge(n) => r.horloge = n,
        Choix::Disposition(n) => r.disposition = n,
        Choix::Couleur(n) => r.couleur = n,
        Choix::Fond(n) => r.fond = n,
        Choix::Curseur(_) | Choix::Voir => {}
    }
}
/// `v` : place du curseur, de 0 à 1.
pub fn regle(c: &mut Config, i: usize, v: f32) {
    let x = &CURSEURS[i];
    *(x.4)(&mut c.repos) = ((x.1 + (x.2 - x.1) * v.clamp(0.0, 1.0)) / x.3).round() * x.3;
}

/// Les trois fonds possibles, lus avant d'ouvrir la page : elle cacherait l'écran.
#[derive(Default)]
pub struct Page { pub fonds: [Source; 3], pub minuteur: Option<(String, String)>, rendu: Option<(u64, Img)>, serie: u32, extinction: Option<u32> }
const L: f32 = 900.0;
const H: f32 = 626.0;
const G: f32 = 500.0;
pub fn taille() -> (f32, f32) { (L, H) }
impl Page {
    /// Les vrais fonds, une fois lus. `extinction` : minutes avant que Windows n'éteigne l'écran.
    pub fn charge(&mut self, fonds: [Source; 3], minuteur: Option<(String, String)>, extinction: Option<u32>) {
        static SERIE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
        (self.fonds, self.minuteur, self.extinction) = (fonds, minuteur, extinction);
        self.serie = SERIE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    pub unsafe fn dessine(&mut self, toile: &mut Toile<'_, Action>, cx: &Contexte, r: R) {
        let c = &cx.cfg.repos;
        let mut lu = c.clone();
        toile.pose(r, Action::Rien);
        toile.g.txt("Écran de veille", R::new(r.x + 24.0, r.y + 12.0, 220.0, 30.0), 18.0, 650, Al::G, bl(0.98));
        let i = R::new(r.x + 180.0, r.y + 17.0, 40.0, 21.0);
        interrupteur(toile.g, i, c.actif, &INTER_PAGE);
        toile.pose(i.inset(-6.0), Action::Repos(Choix::Bascule(MONTRE.len())));
        let x = R::new(r.right() - 48.0, r.y + 12.0, 30.0, 30.0);
        if toile.vise(x) { toile.g.rr(x, 15.0, bl(0.13)); }
        crate::dessin::pictos::croix(toile.g, x.cx(), x.cy(), 4.5, bl(0.85), 1.5);
        toile.pose(x, Action::Referme);

        // aperçu
        let v = R::new(r.x + 24.0, r.y + 54.0, G, G * 9.0 / 16.0);
        self.apercu(toile, cx, v);
        toile.pose(v, Action::Repos(Choix::Voir));
        if toile.vise(v) {
            let b = R::new(v.cx() - 88.0, v.bottom() - 46.0, 176.0, 32.0);
            toile.g.rr(b, 16.0, gris(0.0, 0.6));
            toile.g.txt("Voir en plein écran", b, 12.5, 600, Al::C, bl(0.98));
        }

        // styles
        let mut y = v.bottom() + 12.0;
        let (ho, di, co, fo) = (c.horloge, c.disposition, c.couleur, c.fond);
        rang(toile, v.x, &mut y, "Horloge", HORLOGES.iter().enumerate().map(|(i, n)| (*n, i as u8 == ho, Choix::Horloge(i as u8))));
        rang(toile, v.x, &mut y, "Disposition", DISPOSITIONS.iter().enumerate().map(|(i, n)| (*n, i as u8 == di, Choix::Disposition(i as u8))));
        rang(toile, v.x, &mut y, "Couleur", COULEURS.iter().enumerate().map(|(i, n)| (n.0, i as u8 == co, Choix::Couleur(i as u8))));
        rang(toile, v.x, &mut y, "Arrière-plan", FONDS.iter().enumerate().map(|(i, n)| (*n, i as u8 == fo, Choix::Fond(i as u8))));

        // contenu
        let (x, w) = (v.right() + 28.0, r.right() - 24.0 - v.right() - 28.0);
        toile.g.txt("Ce qui s'affiche", R::new(x, v.y - 4.0, w, 20.0), 12.0, 650, Al::G, bl(0.5));
        for (i, m) in MONTRE.iter().enumerate() {
            let q = R::new(x - 8.0, v.y + 20.0 + i as f32 * 32.0, w + 16.0, 32.0);
            // sans notifications, leur contenu n'a pas de sens
            let eteint = i == 5 && !c.notifs;
            if toile.vise(q) { toile.g.rr(q.inset(1.0), 9.0, bl(0.07)); }
            toile.g.txt(m.0, R::new(if i == 5 { x + 14.0 } else { x }, q.y, w - 62.0, q.h), 12.5, 500, Al::G, bl(if eteint { 0.35 } else { 0.94 }));
            interrupteur(toile.g, R::new(x + w - 38.0, q.cy() - 10.0, 38.0, 20.0), *(m.1)(&mut lu) && !eteint, &INTER_PAGE);
            toile.pose(q, Action::Repos(Choix::Bascule(i)));
        }
        let y = v.y + 20.0 + MONTRE.len() as f32 * 32.0 + 12.0;
        for (i, k) in CURSEURS.iter().enumerate() {
            let (v, y) = (*(k.4)(&mut lu), y + i as f32 * 42.0);
            toile.g.txt(k.0, R::new(x, y, w, 16.0), 12.0, 500, Al::G, bl(0.9));
            toile.g.txt(&(k.5)(v), R::new(x, y, w, 16.0), 12.0, 600, Al::D, bl(0.9));
            let b = R::new(x, y + 17.0, w, 18.0);
            let a = Action::Repos(Choix::Curseur(i));
            glissiere(toile.g, b, (v - k.1) / (k.2 - k.1), toile.vise(b) || toile.tire(&a), true);
            toile.pose(b, a);
        }
        // ce qui empêcherait de la voir
        let note = match self.extinction {
            Some(m) if m as f32 <= c.attente_min => format!("Windows éteint l'écran après {m} min"),
            _ if c.meteo && cx.releves.meteo.lock().unwrap().ville.is_none() => "Météo : choisis ta ville dans l'île".into(),
            _ => "N'importe quelle touche la ferme".into(),
        };
        toile.g.txt(&note, R::new(x, r.bottom() - 30.0, w, 18.0), 11.5, 500, Al::G, bl(0.55));
    }
    unsafe fn apercu(&mut self, toile: &mut Toile<'_, Action>, cx: &Contexte, v: R) {
        let c = &cx.cfg.repos;
        // le fond ne se recalcule que si l'un de ses réglages change
        let k = graine(&format!("repos {} {:.2} {:.2} {}", c.fond, c.flou, c.sombre, self.serie));
        let s = &self.fonds[c.fond.min(2) as usize];
        if self.rendu.as_ref().is_none_or(|x| x.0 != k) {
            let (w, h) = (256usize, 144usize);
            if let Some((k, _)) = self.rendu.take() { toile.g.oublie(k); }
            self.rendu = Some((k, arrondie(Img { w: w as u32, h: h as u32, px: s.clone().floute(c.flou).rend(w, h, c.sombre) }, 7.0)));
        }
        if let Some((k, i)) = &self.rendu { toile.g.image(*k, i, v, 1.0); }
        let (w, h, z) = page(v.w * 3.2, v.h * 3.2);
        let avant = toile.g.loupe(v.x, v.y, z / 3.2);
        toile.g.rogne(R::new(0.0, 0.0, w, h));
        scene(toile.g, cx, w, h, &Scene { teinte: s.teinte(), minuteur: self.minuteur.clone(), seconde: false });
        toile.g.derogne();
        toile.g.rend_vue(avant);
        toile.g.bord(v.inset(-0.5), 13.0, bl(0.16), 1.0);
    }
}
unsafe fn rang<'a>(toile: &mut Toile<'_, Action>, x: f32, y: &mut f32, titre: &str, l: impl Iterator<Item = (&'a str, bool, Choix)>) {
    toile.g.txt(titre, R::new(x, *y, G, 18.0), 12.0, 650, Al::G, bl(0.5));
    let l: Vec<_> = l.collect();
    let w = (G - 6.0 * (l.len() - 1) as f32) / l.len() as f32;
    for (i, (n, on, a)) in l.into_iter().enumerate() {
        toile.bouton(R::new(x + i as f32 * (w + 6.0), *y + 21.0, w, 28.0), n, &PUCE, on, Action::Repos(a));
    }
    *y += 61.0;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chaque_reglage_a_son_champ() {
        let texte = |c: &Config| format!("{c:?}");
        let depart = texte(&Config::default());
        let mut vus = std::collections::HashSet::new();
        for i in 0..=MONTRE.len() {
            let mut c = Config::default();
            applique(&mut c, Choix::Bascule(i));
            assert!(vus.insert(texte(&c)) && texte(&c) != depart);
        }
        for i in 0..CURSEURS.len() {
            let mut c = Config::default();
            regle(&mut c, i, 1.0);
            assert!((*(CURSEURS[i].4)(&mut c.repos) - CURSEURS[i].2).abs() < 1e-3 && vus.insert(texte(&c)));
        }
    }
}
