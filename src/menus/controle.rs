//! Panneau de contrôle : ce qu'Îlots fait sur ce PC, à allumer ou éteindre d'un clic.
use super::*;
use crate::socle::{config::Config, formats::virg};

type Champ = fn(&mut Config) -> &mut bool;
/// Les trois grands interrupteurs, puis les fonctions de la barre.
const GRANDS: [(&str, Champ); 3] = [("Île dynamique", |c| &mut c.ile), ("Fonds d'écran animés", |c| &mut c.fond), ("Écran de veille", |c| &mut c.repos.actif)];
/// Seul grand à avoir sa page : sa carte l'ouvre, son interrupteur l'allume.
const REPOS: usize = 2;
const PETITS: [(&str, Champ); 6] = [
    ("Menu Démarrer", |c| &mut c.menu_demarrer), ("Recherche", |c| &mut c.recherche),
    ("Alt+Tab", |c| &mut c.alt_tab), ("Presse-papiers", |c| &mut c.presse_papiers),
    ("Applis cachées", |c| &mut c.applis_cachees), ("Activités en direct", |c| &mut c.activites),
];
pub fn bascule(c: &mut Config, i: usize) { if let Some(x) = GRANDS.iter().chain(&PETITS).nth(i) { let v = (x.1)(c); *v = !*v; } }

const L: f32 = 344.0;
const GRAND: f32 = 58.0;
const PETIT: f32 = 36.0;
const HAUT_GRANDS: f32 = 46.0;
const HAUT_PETITS: f32 = HAUT_GRANDS + 3.0 * (GRAND + 8.0) + 28.0;
pub fn taille() -> (f32, f32) { (L, HAUT_PETITS + 3.0 * (PETIT + 8.0) + 56.0) }

fn detail(cx: &Contexte, i: usize) -> String {
    let k = cx.releves.lien.cout;
    if i == REPOS { return if cx.cfg.repos.actif { format!("Après {:.0} min, clique pour régler", cx.cfg.repos.attente_min.max(1.0)) } else { "Éteint, clique pour régler".into() }; }
    match (i, cx.cfg.ile, cx.cfg.fond) {
        (0, true, _) => "Affichée en haut de l'écran".into(),
        (0, false, _) => "Éteinte".into(),
        (_, _, false) => "Éteints, ne consomment rien".into(),
        _ if k.pause > 0 => "En pause".into(),
        _ => format!("Processeur {} %, {} Mo", virg(k.cpu as f64, 1), k.ram / 1048576),
    }
}
/// `arme` : « Quitter » attend un second clic.
pub unsafe fn dessine(toile: &mut Toile<'_, Action>, cx: &Contexte, r: R, arme: bool) {
    let mut cfg = cx.cfg.clone();
    let (x, w) = (r.x + 16.0, r.w - 32.0);
    toile.pose(r, Action::Rien);
    toile.g.txt("Îlots", R::new(x + 4.0, r.y + 12.0, 200.0, 24.0), 15.0, 650, Al::G, bl(0.97));
    toile.g.txt(env!("CARGO_PKG_VERSION"), R::new(x, r.y + 12.0, w - 4.0, 24.0), 11.5, 500, Al::D, bl(0.45));
    for (i, (nom, champ)) in GRANDS.iter().enumerate() {
        let c = R::new(x, r.y + HAUT_GRANDS + i as f32 * (GRAND + 8.0), w, GRAND);
        toile.g.rr(c, 14.0, bl(if toile.vise(c) { 0.13 } else { 0.08 }));
        toile.g.txt(nom, R::new(c.x + 16.0, c.y + 10.0, w - 90.0, 20.0), 13.5, 600, Al::G, bl(0.96));
        toile.g.txt(&detail(cx, i), R::new(c.x + 16.0, c.y + 30.0, w - 90.0, 17.0), 11.5, 500, Al::G, bl(0.55));
        let q = R::new(c.right() - 60.0, c.cy() - 11.5, 44.0, 23.0);
        interrupteur(toile.g, q, *champ(&mut cfg), &INTER_ILE);
        toile.pose(c, if i == REPOS { Action::PageRepos } else { Action::Controle(i) });
        if i == REPOS { toile.pose(q.inset(-10.0), Action::Controle(i)); }
    }
    let y = r.y + HAUT_PETITS;
    toile.g.txt("Fonctions d'Îlots, en blanc si allumées", R::new(x + 4.0, y - 25.0, w, 18.0), 11.5, 500, Al::G, bl(0.5));
    let l = (w - 8.0) / 2.0;
    for (i, (nom, champ)) in PETITS.iter().enumerate() {
        let c = R::new(x + (i % 2) as f32 * (l + 8.0), y + (i / 2) as f32 * (PETIT + 8.0), l, PETIT);
        toile.bouton(c, nom, &TUILE, *champ(&mut cfg), Action::Controle(GRANDS.len() + i));
    }
    let y = r.bottom() - 48.0;
    toile.g.rr(R::new(x, y - 6.0, w, 1.0), 0.5, bl(0.10));
    toile.bouton(R::new(x, y + 4.0, l, 32.0), "Tous les réglages", &LIEN, false, Action::Reglages);
    toile.bouton(R::new(x + l + 8.0, y + 4.0, l, 32.0), if arme { "Quitter ? Clique encore" } else { "Quitter Îlots" }, &QUITTER, arme, Action::Arret);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chaque_commande_a_son_champ() {
        let texte = |c: &Config| format!("{c:?}");
        let mut vus = std::collections::HashSet::new();
        for i in 0..GRANDS.len() + PETITS.len() { let mut c = Config::default(); bascule(&mut c, i); assert!(vus.insert(texte(&c)) && texte(&c) != texte(&Config::default())); }
    }
}
