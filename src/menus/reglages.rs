//! Page de réglages, à la place du Bloc-notes : interrupteurs et curseurs, appliqués tout de suite.
use super::*;
use crate::socle::config::Config;

/// Titre et champ d'un interrupteur.
type Choix = (&'static str, fn(&mut Config) -> &mut bool);
const CHOIX: [(&str, &[Choix]); 3] = [
    ("Barre", &[
        ("Îlots groupés au centre", |c| &mut c.centree),
        ("Icônes en noir et blanc", |c| &mut c.icones_noir_et_blanc),
        ("Fond assorti aux fenêtres agrandies", |c| &mut c.fond_assorti),
        ("Barre sur tous les écrans", |c| &mut c.tous_les_ecrans),
        ("Chaque écran montre ses fenêtres", |c| &mut c.fenetres_par_ecran),
        ("Un jeu masque la barre partout", |c| &mut c.jeu_masque_tout),
    ]),
    ("Fonctions", &[
        ("Menu Démarrer d'Îlots", |c| &mut c.menu_demarrer),
        ("Recherche d'Îlots (Win+S)", |c| &mut c.recherche),
        ("Alt+Tab d'Îlots", |c| &mut c.alt_tab),
        ("Activités en direct dans les aperçus", |c| &mut c.activites),
        ("Historique du presse-papiers", |c| &mut c.presse_papiers),
        ("Applis cachées gérées par Îlots", |c| &mut c.applis_cachees),
    ]),
    ("Île et démarrage", &[
        ("Île en haut de l'écran", |c| &mut c.ile),
        ("Ouvrir l'île seulement au clic", |c| &mut c.ile_clic),
        ("Garder l'île sur une fenêtre agrandie", |c| &mut c.ile_agrandie),
        ("Fonds d'écran animés", |c| &mut c.fond),
        ("Températures en Fahrenheit", |c| &mut c.fahrenheit),
        ("Lancer au démarrage de Windows", |c| &mut c.demarrage),
    ]),
];
/// Titre, bornes, lecture, écriture et texte d'un curseur.
type Curseur = (&'static str, f32, f32, fn(&Config) -> f32, fn(&mut Config, f32), fn(f32) -> String);
const CURSEURS: [Curseur; 4] = [
    ("Hauteur de la barre", 36.0, 72.0, |c| c.hauteur, |c, v| c.hauteur = v.round(), |v| format!("{v:.0}")),
    ("Opacité du verre", 0.3, 1.0, |c| c.opacite, |c, v| c.opacite = (v * 100.0).round() / 100.0, |v| format!("{:.0} %", v * 100.0)),
    ("Délai avant un menu", 0.0, 800.0, |c| c.delai_menu_ms as f32, |c, v| c.delai_menu_ms = (v / 10.0).round() as u64 * 10, |v| format!("{v:.0} ms")),
    ("Taille de l'île", 0.7, 1.5, |c| c.ile_taille, |c, v| c.ile_taille = (v * 20.0).round() / 20.0, |v| format!("{:.0} %", v * 100.0)),
];
/// Seul curseur dont l'effet se voit pendant qu'on le glisse.
pub const OPACITE: usize = 1;
const L: f32 = 620.0;
/// Hauteur d'un interrupteur, haut des deux rangées de groupes, et haut d'un titre de groupe.
const PAS: f32 = 34.0;
const RANG1: f32 = 54.0;
const TITRE: f32 = 26.0;
const RANG2: f32 = RANG1 + TITRE + 6.0 * PAS + 8.0;
pub fn taille() -> (f32, f32) { (L, RANG2 + TITRE + 6.0 * PAS + 74.0) }

pub fn bascule(c: &mut Config, i: usize) { if let Some(x) = CHOIX.iter().flat_map(|g| g.1).nth(i) { let v = (x.1)(c); *v = !*v; } }
/// `v` : place du curseur, de 0 à 1.
pub fn regle(c: &mut Config, i: usize, v: f32) { let x = &CURSEURS[i]; (x.4)(c, x.1 + (x.2 - x.1) * v.clamp(0.0, 1.0)); }

pub unsafe fn dessine(toile: &mut Toile<'_, Action>, cx: &Contexte, r: R, differe: bool) {
    // les champs se lisent par la même table qui les modifie : une copie suffit
    let mut cfg = cx.cfg.clone();
    toile.pose(r, Action::Rien);
    toile.g.txt("Réglages", R::new(r.x + 24.0, r.y + 14.0, 300.0, 30.0), 18.0, 650, Al::G, bl(0.98));
    let c = R::new(r.right() - 48.0, r.y + 14.0, 30.0, 30.0);
    if toile.vise(c) { toile.g.rr(c, 15.0, bl(0.13)); }
    crate::dessin::pictos::croix(toile.g, c.cx(), c.cy(), 4.5, bl(0.85), 1.5);
    toile.pose(c, Action::Referme);
    let lc = (r.w - 24.0 * 3.0) / 2.0;
    let (x1, x2) = (r.x + 24.0, r.x + 48.0 + lc);
    let mut i = 0;
    for ((titre, l), (x, y)) in CHOIX.iter().zip([(x1, RANG1), (x2, RANG1), (x1, RANG2)]) {
        toile.g.txt(titre, R::new(x, r.y + y, lc, 22.0), 12.0, 650, Al::G, bl(0.5));
        for (k, c) in l.iter().enumerate() {
            let q = R::new(x - 8.0, r.y + y + TITRE + k as f32 * PAS, lc + 16.0, PAS);
            if toile.vise(q) { toile.g.rr(q.inset(1.0), 9.0, bl(0.07)); }
            toile.g.txt(c.0, R::new(x, q.y, lc - 48.0, PAS), 12.5, 500, Al::G, bl(0.94));
            interrupteur(toile.g, R::new(x + lc - 38.0, q.cy() - 10.0, 38.0, 20.0), *(c.1)(&mut cfg), &INTER_PAGE);
            toile.pose(q, Action::Reglage(i));
            i += 1;
        }
    }
    toile.g.txt("Tailles", R::new(x2, r.y + RANG2, lc, 22.0), 12.0, 650, Al::G, bl(0.5));
    for (i, c) in CURSEURS.iter().enumerate() {
        let (v, y) = ((c.3)(cx.cfg), r.y + RANG2 + 28.0 + i as f32 * 41.0);
        toile.g.txt(c.0, R::new(x2, y, lc, 16.0), 12.0, 500, Al::G, bl(0.9));
        toile.g.txt(&(c.5)(v), R::new(x2, y, lc, 16.0), 12.0, 600, Al::D, bl(0.9));
        let b = R::new(x2, y + 17.0, lc, 18.0);
        let a = Action::Regle(i);
        glissiere(toile.g, b, (v - c.1) / (c.2 - c.1), toile.vise(b) || toile.tire(&a), true);
        toile.pose(b, a);
    }
    let l = (lc - 8.0) / 2.0;
    toile.bouton(R::new(x1, r.bottom() - 50.0, l, 34.0), "Écran de veille…", &FICHIER, false, Action::PageRepos);
    toile.bouton(R::new(x1 + l + 8.0, r.bottom() - 50.0, l, 34.0), "Ouvrir le fichier", &FICHIER, false, Action::Fichier);
    let dit = if differe { "Appliqué à la fermeture de cette page" } else { "Les changements sont immédiats" };
    toile.g.txt(dit, R::new(x2, r.bottom() - 50.0, lc, 34.0), 11.5, 500, Al::D, bl(0.5));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chaque_interrupteur_a_son_champ() {
        // en basculer un ne touche que lui, et le rebasculer rend les réglages d'origine
        let texte = |c: &Config| format!("{c:?}");
        let depart = texte(&Config::default());
        let n = CHOIX.iter().map(|g| g.1.len()).sum::<usize>();
        let mut vus = std::collections::HashSet::new();
        for i in 0..n {
            let mut c = Config::default();
            bascule(&mut c, i);
            assert!(vus.insert(texte(&c)) && texte(&c) != depart);
            bascule(&mut c, i);
            assert_eq!(texte(&c), depart);
        }
        for i in 0..CURSEURS.len() { let mut c = Config::default(); regle(&mut c, i, 1.0); assert_eq!((CURSEURS[i].3)(&c), CURSEURS[i].2); }
    }
}
