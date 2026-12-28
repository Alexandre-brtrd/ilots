//! Page de réglages, à la place du Bloc-notes : interrupteurs et curseurs, appliqués tout de suite.
use crate::config::{self, Config};
use crate::gfx::*;
use crate::ui::*;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// Un réglage demande de tout réinstaller (écrans, zone cachée) : c'est fait à la fermeture de la page.
pub static RELIRE: AtomicBool = AtomicBool::new(false);
type Choix = (&'static str, fn(&mut Config) -> &mut bool, bool);
/// Titre, champ, et « vrai » s'il faut tout réinstaller.
const CHOIX: [(&str, &[Choix]); 3] = [
    ("Barre", &[
        ("Îlots groupés au centre", |c| &mut c.centree, false),
        ("Icônes en noir et blanc", |c| &mut c.icones_noir_et_blanc, false),
        ("Fond assorti aux fenêtres agrandies", |c| &mut c.fond_assorti, false),
        ("Barre sur tous les écrans", |c| &mut c.tous_les_ecrans, true),
        ("Chaque écran montre ses fenêtres", |c| &mut c.fenetres_par_ecran, false),
        ("Un jeu masque la barre partout", |c| &mut c.jeu_masque_tout, false),
    ]),
    ("Fonctions", &[
        ("Menu Démarrer d'Îlots", |c| &mut c.menu_demarrer, false),
        ("Recherche d'Îlots (Win+S)", |c| &mut c.recherche, false),
        ("Alt+Tab d'Îlots", |c| &mut c.alt_tab, false),
        ("Activités en direct dans les aperçus", |c| &mut c.activites, false),
        ("Historique du presse-papiers", |c| &mut c.presse_papiers, false),
        ("Applis cachées gérées par Îlots", |c| &mut c.applis_cachees, true),
    ]),
    ("Île", &[
        ("Île en haut de l'écran", |c| &mut c.ile, false),
        ("Ouvrir l'île seulement au clic", |c| &mut c.ile_clic, false),
        ("Garder l'île sur une fenêtre agrandie", |c| &mut c.ile_agrandie, false),
        ("Températures en Fahrenheit", |c| &mut c.fahrenheit, false),
    ]),
];
/// Titre, bornes, lecture, écriture, texte, et « tout réinstaller ».
type Curseur = (&'static str, f32, f32, fn(&Config) -> f32, fn(&mut Config, f32), fn(f32) -> String, bool);
const CURSEURS: [Curseur; 4] = [
    ("Hauteur de la barre", 36.0, 72.0, |c| c.hauteur, |c, v| c.hauteur = v.round(), |v| format!("{v:.0}"), true),
    ("Opacité du verre", 0.3, 1.0, |c| c.opacite, |c, v| c.opacite = (v * 100.0).round() / 100.0, |v| format!("{:.0} %", v * 100.0), false),
    ("Délai avant un menu", 0.0, 800.0, |c| c.delai_menu_ms as f32, |c, v| c.delai_menu_ms = (v / 10.0).round() as u64 * 10, |v| format!("{v:.0} ms"), false),
    ("Taille de l'île", 0.7, 1.5, |c| c.ile_taille, |c, v| c.ile_taille = (v * 20.0).round() / 20.0, |v| format!("{:.0} %", v * 100.0), false),
];
const L: f32 = 620.0;
const PAS: f32 = 34.0;
fn champ(i: usize) -> Option<&'static Choix> { CHOIX.iter().flat_map(|g| g.1).nth(i) }
pub fn taille() -> (f32, f32) { (L, 54.0 + 26.0 + 6.0 * PAS + 34.0 + 5.0 * PAS + 30.0 + 48.0) }

impl Ui {
    /// Ouvre la page au milieu de l'écran du curseur.
    pub unsafe fn ouvre_reglages(&mut self) {
        let mut p = windows::Win32::Foundation::POINT::default();
        let _ = windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut p);
        let n = self.barres.iter().position(|b| p.x >= b.rc.left && p.x < b.rc.right && p.y >= b.rc.top && p.y < b.rc.bottom).unwrap_or(0);
        if self.barres.is_empty() { return; }
        self.ferme_menu();
        self.ouvre_menu(n, Zone::Reglages);
    }
    fn garde(&mut self) { if self.cfg_ok { config::ecrit(&self.cfg); } }
    pub unsafe fn reglage(&mut self, i: usize) {
        let Some(c) = champ(i) else { return };
        let v = (c.1)(&mut self.cfg);
        *v = !*v;
        if c.2 { RELIRE.store(true, Relaxed); }
        self.garde();
        self.maj_fenetres();
        self.verifie_jeu();
        self.redessine_tout();
        self.redessine_menu();
    }
    pub unsafe fn regle_curseur(&mut self, i: usize, v: f32) {
        let c = &CURSEURS[i];
        (c.4)(&mut self.cfg, c.1 + (c.2 - c.1) * v.clamp(0.0, 1.0));
        if c.6 { RELIRE.store(true, Relaxed); }
        if i == 1 { self.redessine_tout(); }
    }
    pub fn fin_curseur(&mut self) { self.garde(); }
    pub unsafe fn m_reglages(&mut self, r: R, p: (f32, f32)) {
        self.menu_zone(r, Action::Rien);
        self.g.txt("Réglages", R::new(r.x + 24.0, r.y + 14.0, 300.0, 30.0), 18.0, 650, Al::G, bl(0.98));
        let lc = (r.w - 24.0 * 3.0) / 2.0;
        let mut i = 0;
        for (g, (titre, l)) in CHOIX.iter().enumerate() {
            let (x, mut y) = match g { 0 => (r.x + 24.0, r.y + 54.0), 1 => (r.x + 48.0 + lc, r.y + 54.0), _ => (r.x + 24.0, r.y + 54.0 + 26.0 + 6.0 * PAS + 8.0) };
            self.g.txt(titre, R::new(x, y, lc, 22.0), 12.0, 650, Al::G, bl(0.5));
            y += 26.0;
            for c in l.iter() {
                let on = *(c.1)(&mut self.cfg);
                let q = R::new(x - 8.0, y, lc + 16.0, PAS);
                if q.has(p.0, p.1) { self.g.rr(q.inset(1.0), 9.0, bl(0.07)); }
                self.g.txt(c.0, R::new(x, y, lc - 48.0, PAS), 12.5, 500, Al::G, bl(0.94));
                let b = R::new(x + lc - 38.0, y + PAS / 2.0 - 10.0, 38.0, 20.0);
                self.g.rr(b, 10.0, bl(if on { 0.95 } else { 0.2 }));
                self.g.rond(if on { b.right() - 10.0 } else { b.x + 10.0 }, b.cy(), 7.0, if on { gris(0.05, 1.0) } else { bl(0.92) });
                self.menu_zone(q, Action::Reglage(i));
                y += PAS; i += 1;
            }
        }
        let (x, mut y) = (r.x + 48.0 + lc, r.y + 54.0 + 26.0 + 6.0 * PAS + 8.0);
        self.g.txt("Tailles", R::new(x, y, lc, 22.0), 12.0, 650, Al::G, bl(0.5));
        y += 28.0;
        for (i, c) in CURSEURS.iter().enumerate() {
            let v = (c.3)(&self.cfg);
            self.g.txt(c.0, R::new(x, y, lc, 16.0), 12.0, 500, Al::G, bl(0.9));
            self.g.txt(&(c.5)(v), R::new(x, y, lc, 16.0), 12.0, 600, Al::D, bl(0.9));
            let b = R::new(x, y + 17.0, lc, 18.0);
            let a = Action::Regle(i);
            glissiere(&self.g, b, (v - c.1) / (c.2 - c.1), b.has(p.0, p.1) || self.tire(&a), true);
            self.menu_zone(b, a);
            y += 41.0;
        }
        let b = R::new(r.x + 24.0, r.bottom() - 50.0, lc, 34.0);
        self.g.rr(b, 11.0, bl(if b.has(p.0, p.1) { 0.18 } else { 0.08 }));
        self.g.txt("Ouvrir le fichier de réglages", b, 12.0, 600, Al::C, bl(0.9));
        self.menu_zone(b, Action::Fichier);
        self.g.txt(if RELIRE.load(Relaxed) { "Appliqué à la fermeture de cette page" } else { "Les changements sont immédiats" }, R::new(r.x + 48.0 + lc, r.bottom() - 50.0, lc, 34.0), 11.5, 500, Al::D, bl(0.5));
    }
}
