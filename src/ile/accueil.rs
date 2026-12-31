//! La pilule compacte, et la page d'accueil : musique, minuteur et quatre boutons au choix.
use super::*;
use crate::releves::{media::Morceau, rapides};

/// Clé dans les réglages, et nom.
pub const BOUTONS: [(&str, &str); 8] = [
    ("micro", "Micro"), ("capture", "Capture"), ("eveil", "Rester éveillé"), ("sombre", "Mode sombre"),
    ("verrou", "Verrouiller"), ("bluetooth", "Bluetooth"), ("calcul", "Calculatrice"), ("claude", "Claude Code"),
];
/// Hauteur de la musique, de l'heure qui la remplace, puis du minuteur et des boutons.
const MUSIQUE: f32 = 134.0;
const HEURE: f32 = 58.0;
const RANGEE: f32 = 76.0;
pub fn haut(cx: &Contexte) -> f32 { 16.0 + if cx.releves.media.lock().unwrap().is_some() { MUSIQUE } else { HEURE } + 2.0 * RANGEE }

/// Place d'un compte à rebours dans la pilule.
const COMPTE: f32 = 84.0;
fn large_pomo(p: &Pomo) -> f32 { if p.phase == Phase::Travail { COMPTE } else { COMPTE + 20.0 } }

impl Ile {
    pub fn large_compact(&self, joue: bool, temoins: f32) -> f32 {
        let minuteur = if self.minuteur.is_some() { COMPTE } else { 0.0 };
        (if joue { 118.0 } else { 14.0 }) + minuteur + self.pomo.as_ref().map(large_pomo).unwrap_or(0.0) + temoins * 24.0 + 6.0
    }
    pub unsafe fn compact(&mut self, toile: &mut Toile<'_, Geste>, cx: &Contexte, r: R) {
        let g = &mut *toile.g;
        let mut x = r.x + 9.0;
        if cx.releves.musique_joue() {
            pochette(g, cx.releves.media.lock().unwrap().as_ref(), R::new(r.x + 6.0, r.y + 5.0, 22.0, 22.0), 6.0, true);
            ondes(g, cx.releves.depart, r.x + 88.0, r.cy(), true);
            x = r.x + 122.0;
        }
        let mut compte = |x: f32, d: &Decompte, tasse: bool, point: bool| {
            let c = bl(if d.marche() { 0.97 } else { 0.5 });
            anneau(g, x + 10.0, r.cy(), 7.5, 2.6, Some(d.part() * 100.0));
            if point { g.rond(x + 10.0, r.cy(), 2.4, c); }
            if tasse { dessine_geste(g, 2, x + 32.0, r.cy(), 14.0, c); }
            g.txt(&decompte(d.reste()), R::new(x + if tasse { 44.0 } else { 24.0 }, r.y, 58.0, r.h), 13.0, 600, Al::G, c);
        };
        if let Some(m) = &self.minuteur { compte(x, m, false, false); x += COMPTE; }
        if let Some(p) = &self.pomo { let t = p.phase == Phase::Travail; compte(x, &p.d, !t, t); x += large_pomo(p); }
        for (k, on) in [self.micro_actif, self.camera_active, self.eveil].into_iter().enumerate() {
            if on { dessine_geste(toile.g, k, x + 11.0, r.cy(), 14.0, bl(0.92)); x += 24.0; }
        }
    }
    pub unsafe fn accueil(&mut self, toile: &mut Toile<'_, Geste>, cx: &Contexte, r: R) {
        let (x0, w) = (r.x + 18.0, r.w - 36.0);
        let mut y = r.y + 16.0;
        let m = cx.releves.media.lock().unwrap().clone();
        if let Some(m) = &m { musique(toile, cx, R::new(x0, y, w, MUSIQUE), m); y += MUSIQUE; }
        else { self.heure(toile, cx, R::new(x0, y, w, HEURE)); y += HEURE; }
        toile.g.trait_((x0, y - 5.0), (x0 + w, y - 5.0), bl(0.10), 1.0);
        self.minuteur(toile, cx, R::new(x0, y, w, RANGEE));
        y += RANGEE;
        toile.g.trait_((x0, y - 5.0), (x0 + w, y - 5.0), bl(0.10), 1.0);
        self.boutons(toile, cx, R::new(x0, y, w, RANGEE));
    }
    unsafe fn heure(&self, toile: &mut Toile<'_, Geste>, cx: &Contexte, r: R) {
        let t = heure();
        toile.g.txt(&format!("{:02}:{:02}", t.wHour, t.wMinute), R::new(r.x, r.y, 110.0, 40.0), 27.0, 600, Al::G, bl(0.99));
        let temp = cx.releves.meteo.lock().unwrap().temps.as_ref().map(|t| format!(" · {}", pages::degres(cx, t.temp))).unwrap_or_default();
        let d = format!("{} {} {}{temp}", JOURS[t.wDayOfWeek as usize], t.wDay, MOIS[t.wMonth as usize - 1]);
        toile.g.txt(&d, R::new(r.x + 110.0, r.y, r.w - 110.0, 40.0), 13.0, 500, Al::D, bl(0.6));
    }
    unsafe fn minuteur(&self, toile: &mut Toile<'_, Geste>, cx: &Contexte, r: R) {
        let (x0, y) = (r.x, r.y);
        if let Some(m) = &self.minuteur {
            anneau(toile.g, x0 + 21.0, y + 33.0, 17.0, 4.5, Some(m.part() * 100.0));
            toile.g.txt(&decompte(m.reste()), R::new(x0 + 52.0, y + 13.0, 100.0, 40.0), 25.0, 600, Al::G, bl(if m.marche() { 0.99 } else { 0.5 }));
            for (k, (t, a)) in [(if m.marche() { "Pause" } else { "Reprendre" }, Geste::Suspend), ("+ 1 min", Geste::Ajoute), ("Arrêter", Geste::Arrete)].into_iter().enumerate() {
                toile.bouton(R::new(r.right() - 210.0 + k as f32 * 72.0, y + 18.0, 66.0, 30.0), t, &MINUTEUR, false, a);
            }
            return;
        }
        toile.g.txt("Minuteur", R::new(x0, y + 2.0, 120.0, 22.0), 12.0, 600, Al::G, bl(0.6));
        // raccourci vers la page du Pomodoro
        let q = R::new(r.right() - 124.0, y + 2.0, 124.0, 22.0);
        let c = bl(if toile.vise(q) { 1.0 } else { 0.6 });
        let t = match &self.pomo { Some(p) => format!("Pomodoro {}", decompte(p.d.reste())), None => "Pomodoro".into() };
        toile.g.txt(&t, R::new(q.x, q.y, q.w - 12.0, q.h), 12.0, 600, Al::D, c);
        pointe(toile.g, q.right() - 4.75, q.cy(), 1.75, 3.5, c, 1.5);
        toile.pose(q, Geste::Page(POMO));
        let c = (r.w - 4.0 * 8.0) / 5.0;
        for (k, m) in cx.cfg.ile_minuteurs.iter().take(5).enumerate() {
            toile.bouton(R::new(x0 + k as f32 * (c + 8.0), y + 27.0, c, 32.0), &format!("{m} min"), &MINUTEUR, false, Geste::Lance(*m));
        }
    }
    unsafe fn boutons(&self, toile: &mut Toile<'_, Geste>, cx: &Contexte, r: R) {
        let (sombre, bt) = { let e = cx.releves.rapides.lock().unwrap(); (e.sombre, e.bluetooth == Some(true)) };
        let l: Vec<_> = cx.cfg.ile_boutons.iter().filter_map(|b| BOUTONS.iter().find(|x| x.0 == b)).take(4).collect();
        let c = r.w / l.len().max(1) as f32;
        for (k, &(cle, nom)) in l.into_iter().enumerate() {
            let on = match cle { "micro" => self.micro_coupe == Some(true), "eveil" => self.eveil, "sombre" => sombre, "bluetooth" => bt, _ => false };
            let q = R::new(r.x + k as f32 * c, r.y, c, 70.0);
            let s = toile.vise(q);
            let (x, y) = (q.cx(), r.y + 25.0);
            toile.g.rond(x, y, 20.0, bl(match (on, s) { (true, true) => 1.0, (true, _) => 0.94, (_, true) => 0.24, _ => 0.13 }));
            let co = if on { gris(0.04, 1.0) } else { bl(0.94) };
            let carre = R::new(x - 10.0, y - 10.0, 20.0, 20.0);
            match cle {
                "sombre" => pictogramme(toile.g, rapides::SOMBRE, carre, on, 1.0),
                "bluetooth" => pictogramme(toile.g, rapides::BLUETOOTH, carre, on, 1.0),
                // une invite de commande
                "claude" => {
                    toile.g.poly(&[(x - 7.0, y - 6.0), (x - 1.0, y), (x - 7.0, y + 6.0)], false, co, 1.9);
                    toile.g.trait_((x + 1.0, y + 6.0), (x + 8.0, y + 6.0), co, 1.9);
                }
                _ => dessine_geste(toile.g, match cle { "micro" => 0, "eveil" => 2, "verrou" => 4, "calcul" => 5, _ => 3 }, x, y, 19.0, co),
            }
            let coupe = cle == "micro" && on;
            if coupe { toile.g.trait_((x - 7.5, y - 7.5), (x + 7.5, y + 7.5), co, 1.8); }
            toile.g.txt(if coupe { "Micro coupé" } else { nom }, R::new(q.x, r.y + 49.0, q.w, 18.0), 10.5, 500, Al::C, bl(if s || on { 0.95 } else { 0.62 }));
            toile.pose(q, Geste::Bouton(cle));
        }
    }
}
unsafe fn musique(toile: &mut Toile<'_, Geste>, cx: &Contexte, r: R, m: &Morceau) {
    let (x0, y, w) = (r.x, r.y, r.w);
    pochette(toile.g, Some(m), R::new(x0, y, 58.0, 58.0), 13.0, true);
    toile.g.txt(&m.titre, R::new(x0 + 72.0, y + 6.0, w - 106.0, 24.0), 15.5, 650, Al::G, bl(0.99));
    toile.g.txt(&m.artiste, R::new(x0 + 72.0, y + 30.0, w - 106.0, 20.0), 12.5, 500, Al::G, bl(0.6));
    ondes(toile.g, cx.releves.depart, r.right() - 24.0, y + 20.0, m.joue);
    toile.pose(R::new(x0, y, w, 58.0), Geste::Appli);
    let b = R::new(x0 + 40.0, y + 66.0, w - 80.0, 18.0);
    let connue = m.duree > 0.0;
    let e = if toile.vise(b) && connue { 7.0 } else { 5.0 };
    avancement(toile.g, R::new(b.x, b.cy() - e / 2.0, b.w, e), if connue { (m.position() / m.duree) as f32 } else { 0.0 }, 0.18, 0.95);
    if connue {
        toile.g.txt(&chrono(m.position()), R::new(x0, b.y, 36.0, 18.0), 10.5, 500, Al::G, bl(0.55));
        toile.g.txt(&chrono(m.duree), R::new(r.right() - 36.0, b.y, 36.0, 18.0), 10.5, 500, Al::D, bl(0.55));
        toile.pose(b, Geste::Va);
    }
    for (k, a) in [Geste::Precedent, Geste::Pause, Geste::Suivant].into_iter().enumerate() {
        let c = R::new(r.cx() - 72.0 + k as f32 * 50.0, y + 88.0, 44.0, 38.0);
        let s = toile.vise(c);
        let (x, y, co) = (c.cx(), c.cy(), bl(if s { 1.0 } else { 0.88 }));
        if s { toile.g.rond(x, y, 19.0, bl(0.12)); }
        if k != 1 {
            let q = if k == 0 { -1.0 } else { 1.0 };
            for d in [-7.5, 1.0] { toile.g.poly(&[(x + q * d, y - 6.5), (x + q * d, y + 6.5), (x + q * (d + 8.0), y)], true, co, 0.0); }
        } else if m.joue { for d in [-6.5, 2.0] { toile.g.rr(R::new(x + d, y - 9.0, 4.5, 18.0), 1.6, co); } }
        else { toile.g.poly(&[(x - 6.0, y - 9.5), (x - 6.0, y + 9.5), (x + 10.0, y)], true, co, 0.0); }
        toile.pose(c, a);
    }
}
