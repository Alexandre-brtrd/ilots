//! Démarrer, la recherche et « + » : trois pages où l'on tape.
use super::*;
use crate::socle::formats::*;
use crate::releves::recherche::{self, Genre, Trouvaille};
use crate::dessin::pictos::*;

/// Lignes visibles dans la liste des applis à ajouter.
const LIGNES: usize = 9;
/// Hauteur du champ de recherche sur l'écran, en part de la place libre.
pub const HAUT: f32 = 0.17;
/// Largeur d'une case et sa hauteur, dans les rangées de grandes icônes.
const CASES: f32 = 76.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Page { Demarrer, Recherche, Ajouter }
pub struct Lanceur {
    pub page: Page, haut: f32,
    pub saisie: Saisie,
    /// Ligne choisie au clavier : la même que celle qui est éclairée, et celle qu'ouvre Entrée. Aucune tant qu'on n'a rien tapé.
    pub choix: Option<usize>,
    pub defile: usize,
    /// Démarrer montre toutes les applis, plutôt que les éléments récents.
    pub toutes: bool,
    /// Bouton d'alimentation qui attend confirmation.
    pub arme: Option<usize>,
    pub trouvailles: Vec<Trouvaille>,
}
impl Lanceur {
    pub fn neuf(page: Page, haut: f32) -> Lanceur {
        Lanceur { page, haut, saisie: Saisie::neuve(60), choix: None, defile: 0, toutes: false, arme: None, trouvailles: vec![] }
    }
    pub fn taille(&self) -> (f32, f32) {
        match self.page {
            Page::Demarrer => (680.0, 720.0f32.min(self.haut - 24.0)),
            Page::Ajouter => (340.0, 68.0 + LIGNES as f32 * 40.0),
            Page::Recherche if self.saisie.vide() => (620.0, 64.0),
            Page::Recherche => {
                let l = &self.trouvailles;
                let titres = (0..l.len()).filter(|&i| i == 0 || recherche::section(l[i].genre) != recherche::section(l[i - 1].genre)).count();
                (620.0, 76.0 + titres as f32 * 26.0 + l.len().max(1) as f32 * 42.0)
            }
        }
    }
    /// Lignes de résultats qui tiennent sous le champ, sans toucher la barre.
    fn place(&self) -> usize { (((self.haut * (1.0 - HAUT) - 72.0 - 3.0 * 26.0 - 40.0) / 42.0).max(3.0)) as usize }
    /// Relance la recherche : on a tapé, ou d'autres noms sont arrivés.
    pub fn cherche(&mut self, cx: &Contexte) {
        // la sélection suit son résultat si la liste s'enrichit pendant qu'on choisit
        let avant = self.choix.filter(|c| *c > 0).and_then(|c| self.trouvailles.get(c)).map(|t| t.ep.clone());
        let applis = cx.releves.catalogue.lock().unwrap().clone();
        self.trouvailles = recherche::trouve(&self.saisie.texte, &applis, &cx.releves.index, self.place());
        let suivi = avant.and_then(|e| self.trouvailles.iter().position(|t| t.ep == e));
        self.choix = suivi.or(Some(0)).filter(|_| !self.trouvailles.is_empty());
    }
    /// Applis du catalogue qui correspondent à ce qu'on tape, avec leur rang.
    fn applis(&self, cx: &Contexte) -> Vec<(usize, Epingle)> {
        let f = sans_accent(&self.saisie.texte);
        let catalogue = cx.releves.catalogue.lock().unwrap();
        let mut v: Vec<_> = catalogue.iter().cloned().enumerate().filter(|e| f.split_whitespace().all(|m| sans_accent(&e.1.nom).contains(m))).collect();
        if !f.is_empty() { v.sort_by_key(|e| !sans_accent(&e.1.nom).starts_with(&f)); }
        v
    }
    pub fn molette(&mut self, d: i32) -> bool {
        if self.page == Page::Recherche { return false; }
        self.arme = None;
        defile(&mut self.defile, d, if self.page == Page::Demarrer { 2 } else { 3 })
    }
    /// Premier clic : demande confirmation. Second clic : vrai. Seuls Redémarrer et Éteindre en ont besoin.
    pub fn arme(&mut self, i: usize) -> bool {
        if i < 3 || self.arme == Some(i) { return true; }
        self.arme = Some(i);
        false
    }
    pub fn tape(&mut self, c: char, cx: &Contexte) -> Frappe {
        if c == '\u{1b}' { return Frappe::Ferme; }
        if !self.saisie.tape(c) { return Frappe::Rien; }
        self.defile = 0;
        self.choix = (!self.saisie.vide()).then_some(0);
        if self.page == Page::Recherche { self.cherche(cx); }
        Frappe::Redessine
    }
    /// Flèches et Entrée.
    pub fn touche(&mut self, v: VIRTUAL_KEY, cx: &Contexte) -> Frappe {
        if self.page == Page::Recherche {
            let n = self.trouvailles.len();
            if n == 0 { return Frappe::Rien; }
            let c = self.choix.unwrap_or(0);
            match v {
                VK_RETURN => return self.trouvailles.get(c).map(|t| Frappe::Fait(Action::Lance(t.ep.clone()))).unwrap_or(Frappe::Rien),
                VK_DOWN | VK_TAB => self.choix = Some((c + 1) % n),
                VK_UP => self.choix = Some((c + n - 1) % n),
                _ => return Frappe::Rien,
            }
            return Frappe::Redessine;
        }
        let demarrer = self.page == Page::Demarrer;
        // sans rien taper, Démarrer ne montre pas de liste à parcourir
        if demarrer && self.saisie.vide() { return Frappe::Rien; }
        let l = self.applis(cx);
        if l.is_empty() { return Frappe::Rien; }
        if v == VK_RETURN {
            let Some((rang, e)) = self.choix.and_then(|c| l.get(c).cloned()) else { return Frappe::Rien };
            return Frappe::Fait(if demarrer { Action::Lance(e) } else { Action::Choisit(rang) });
        }
        let pas = if demarrer { 2 } else { 1 };
        let max = l.len() - 1;
        self.choix = match (v, self.choix) {
            (VK_DOWN, None) => Some(self.defile.min(max)),
            (VK_DOWN, Some(c)) => Some((c + pas).min(max)),
            (VK_UP, Some(c)) => Some(c.saturating_sub(pas)),
            (VK_RIGHT, Some(c)) if demarrer => Some((c + 1).min(max)),
            (VK_LEFT, Some(c)) if demarrer => Some(c.saturating_sub(1)),
            _ => return Frappe::Rien,
        };
        Frappe::Redessine
    }
    /// Fait défiler la liste pour que la ligne choisie reste visible, sans dépasser la fin.
    fn suit(&mut self, visibles: usize, total: usize, colonnes: usize) {
        if let Some(c) = self.choix.map(|c| c / colonnes) {
            if c >= self.defile + visibles { self.defile = c + 1 - visibles; }
            if c < self.defile { self.defile = c; }
        }
        self.defile = self.defile.min(total.saturating_sub(visibles));
    }

    pub unsafe fn dessine(&mut self, toile: &mut Toile<'_, Action>, cx: &Contexte, r: R) {
        match self.page {
            Page::Demarrer => self.demarrer(toile, cx, r),
            Page::Recherche => self.recherche(toile, cx, r),
            Page::Ajouter => self.ajouter(toile, cx, r)
        }
    }
    unsafe fn champ(&self, toile: &mut Toile<'_, Action>, c: R, invite: &str) {
        let vide = self.saisie.vide();
        let t = if vide { invite } else { &self.saisie.texte };
        toile.g.rr(c, 12.0, bl(0.10));
        loupe(toile.g, c.x + 18.0, c.cy(), 14.0, false);
        toile.g.txt(t, R::new(c.x + 36.0, c.y, c.w - 46.0, c.h), 13.0, 500, Al::G, bl(if vide { 0.45 } else { 0.97 }));
        let x = c.x + 36.0 + if vide { -2.0 } else { toile.g.largeur(t, 13.0, 500).min(c.w - 48.0) + 1.5 };
        toile.g.rr(R::new(x, c.y + 11.0, 1.4, c.h - 22.0), 0.7, bl(0.8));
    }
    unsafe fn recherche(&self, toile: &mut Toile<'_, Action>, cx: &Contexte, r: R) {
        let c = R::new(r.x + 8.0, r.y + 8.0, r.w - 16.0, 48.0);
        loupe(toile.g, c.x + 24.0, c.cy(), 18.0, false);
        let vide = self.saisie.vide();
        let t = if vide { "Applis, fichiers, paramètres" } else { &self.saisie.texte };
        let lt = toile.g.largeur(t, 18.0, 500);
        let place = c.w - 66.0;
        // un texte trop long glisse vers la gauche : on voit toujours ce qu'on tape
        toile.g.txt_defile(
            t, R::new(c.x + 48.0, c.y, place, c.h), 18.0, 500, bl(if vide { 0.40 } else { 0.98 }), (lt - place + 4.0).max(0.0), lt.max(place) + 400.0
        );
        toile.g.rr(R::new(c.x + 48.0 + if vide { -3.0 } else { lt.min(place - 4.0) + 2.0 }, c.cy() - 11.0, 1.6, 22.0), 0.8, bl(0.85));
        if vide { return; }
        toile.g.trait_((r.x + 18.0, r.y + 62.0), (r.right() - 18.0, r.y + 62.0), bl(0.09), 1.0);
        let mut y = r.y + 68.0;
        if self.trouvailles.is_empty() {
            let t = if cx.releves.index.lock().unwrap().fini { "Aucun résultat" } else { "Recherche…" };
            toile.g.txt(t, R::new(r.x, y, r.w, 42.0), 13.0, 500, Al::C, bl(0.55));
            return;
        }
        let mut avant = None;
        for (i, t) in self.trouvailles.iter().enumerate() {
            let section = recherche::section(t.genre);
            if avant != Some(section) {
                avant = Some(section);
                let titre = match t.genre { Genre::Appli => "Applis", Genre::Reglage => "Paramètres", _ => "Fichiers et dossiers" };
                toile.g.txt(titre, R::new(r.x + 22.0, y + 3.0, 300.0, 20.0), 11.0, 600, Al::G, bl(0.5));
                y += 26.0;
            }
            let c = R::new(r.x + 8.0, y, r.w - 16.0, 42.0);
            let choisie = self.choix == Some(i);
            let vive = choisie || toile.vise(c);
            if vive { toile.g.rr(c.inset(1.0), 11.0, bl(if choisie { 0.15 } else { 0.07 })); }
            let a = Appli { cle: cle_trouvaille(t), epingle: Some(source_icone(t)), ..Appli::sans_fenetre(&t.ep) };
            toile.icone(cx, &a, R::new(c.x + 12.0, c.y + 8.0, 26.0, 26.0), vive, if vive { 1.0 } else { 0.85 });
            let fichier = matches!(t.genre, Genre::Fichier | Genre::Dossier);
            let ln = if fichier { c.w * 0.54 } else { c.w - 170.0 };
            toile.g.txt(&t.ep.nom, R::new(c.x + 50.0, c.y, ln - 50.0, c.h), 13.5, 500, Al::G, bl(if vive { 1.0 } else { 0.86 }));
            if fichier { toile.g.txt(&t.detail, R::new(c.x + ln + 10.0, c.y, c.w - ln - 24.0, c.h), 11.5, 500, Al::D, bl(0.48)); }
            if choisie && !fichier { toile.g.txt("Clic droit : options", R::new(c.x, c.y, c.w - 14.0, c.h), 11.5, 500, Al::D, bl(0.42)); }
            toile.pose(c, Action::Lance(t.ep.clone()));
            y += 42.0;
        }
    }
    unsafe fn demarrer(&mut self, toile: &mut Toile<'_, Action>, cx: &Contexte, r: R) {
        self.champ(toile, R::new(r.x + 18.0, r.y + 18.0, r.w - 36.0, 40.0), "Chercher une appli");
        let mut y = r.y + 72.0;
        let cherche = !self.saisie.vide();
        let ep = &cx.applis.ep;
        if !cherche && !ep.is_empty() {
            titre(toile, "Épinglées", r.x + 24.0, y);
            y += 26.0;
            let w = (r.w - 32.0) / 8.0;
            for (i, a) in ep.iter().take(24).enumerate() {
                let c = R::new(r.x + 16.0 + (i % 8) as f32 * w, y + (i / 8) as f32 * CASES, w, CASES - 2.0);
                tuile_appli(toile, cx, a, c, &RANGEE, cx.applis.vivante(a));
                if let Some(e) = &a.epingle { toile.pose(c, Action::Lance(e.clone())); }
            }
            y += (ep.len().min(24)).div_ceil(8) as f32 * CASES + 10.0;
        }
        if cherche || self.toutes { self.toutes_les_applis(toile, cx, r, y); } else { recents(toile, cx, r, y); }
        self.pied(toile, r);
    }
    /// Toutes les applis, ou celles qui correspondent à ce qu'on tape, sur deux colonnes.
    unsafe fn toutes_les_applis(&mut self, toile: &mut Toile<'_, Action>, cx: &Contexte, r: R, mut y: f32) {
        let cherche = !self.saisie.vide();
        titre(toile, if cherche { "Résultats" } else { "Toutes les applis" }, r.x + 24.0, y);
        if !cherche { bouton_toutes(toile, r, y, "‹  Récents"); }
        y += 26.0;
        let l = self.applis(cx);
        let rangs = ((r.bottom() - 64.0 - y) / 42.0) as usize;
        let total = l.len().div_ceil(2);
        self.suit(rangs, total, 2);
        if l.is_empty() { rien(toile, cx, R::new(r.x, y + 10.0, r.w, 40.0)); }
        let w = (r.w - 40.0) / 2.0;
        for (j, (_, e)) in l.iter().enumerate().skip(self.defile * 2).take(rangs * 2) {
            let k = j - self.defile * 2;
            let c = R::new(r.x + 16.0 + (k % 2) as f32 * w, y + (k / 2) as f32 * 42.0, w, 42.0);
            let s = toile.vise(c);
            if s || self.choix == Some(j) { toile.g.rr(c.inset(1.5), 11.0, bl(if s { 0.12 } else { 0.08 })); }
            toile.icone(cx, &Appli::sans_fenetre(e), R::new(c.x + 11.0, c.y + 9.0, 24.0, 24.0), s || cherche, 1.0);
            toile.g.txt(&e.nom, R::new(c.x + 46.0, c.y, c.w - 56.0, c.h), 13.0, 500, Al::G, bl(if s { 1.0 } else { 0.86 }));
            toile.pose(c, Action::Lance(e.clone()));
        }
        ascenseur(toile.g, R::new(r.right() - 10.0, y, 3.0, rangs as f32 * 42.0), self.defile as f32, rangs as f32, total as f32, 18.0, 0.3);
    }
    /// Session et alimentation.
    unsafe fn pied(&self, toile: &mut Toile<'_, Action>, r: R) {
        let b = r.bottom() - 56.0;
        toile.g.trait_((r.x + 18.0, b), (r.right() - 18.0, b), bl(0.09), 1.0);
        pictogramme(toile.g, 21, R::new(r.x + 24.0, b + 18.0, 20.0, 20.0), false, 0.85);
        toile.g.txt(&std::env::var("USERNAME").unwrap_or_default(), R::new(r.x + 54.0, b, 180.0, 56.0), 13.0, 600, Al::G, bl(0.9));
        let mut dit = None;
        for (i, (ic, nom)) in [(14, "Paramètres"), (18, "Verrouiller"), (6, "Veille"), (19, "Redémarrer"), (20, "Éteindre")].into_iter().enumerate() {
            let c = R::new(r.right() - 18.0 - (5 - i) as f32 * 44.0, b + 8.0, 40.0, 40.0);
            let (s, a) = (toile.vise(c), self.arme == Some(i));
            if a || s { toile.g.rr(c, 12.0, bl(if a { 0.95 } else { 0.13 })); }
            pictogramme(toile.g, ic, R::new(c.cx() - 10.0, c.cy() - 10.0, 20.0, 20.0), a, if a { 1.0 } else { 0.9 });
            if a { dit = Some(format!("{nom} : reclique pour confirmer")); } else if s && dit.is_none() { dit = Some(nom.to_string()); }
            toile.pose(c, Action::Energie(i));
        }
        if let Some(t) = dit { toile.g.txt(&t, R::new(r.x + 200.0, b, r.w - 200.0 - 5.0 * 44.0 - 30.0, 56.0), 12.0, 500, Al::D, bl(0.65)); }
    }
    unsafe fn ajouter(&mut self, toile: &mut Toile<'_, Action>, cx: &Contexte, r: R) {
        self.champ(toile, R::new(r.x + 14.0, r.y + 14.0, r.w - 28.0, 36.0), "Chercher une appli à ajouter");
        let l = self.applis(cx);
        if l.is_empty() { rien(toile, cx, R::new(r.x, r.y + 60.0, r.w, 40.0)); return; }
        self.suit(LIGNES, l.len(), 1);
        let ep = cx.cfg.epingles.as_deref().unwrap_or(&[]);
        for (j, (rang, e)) in l.iter().enumerate().skip(self.defile).take(LIGNES) {
            let c = R::new(r.x + 10.0, r.y + 58.0 + (j - self.defile) as f32 * 40.0, r.w - 20.0, 40.0);
            let s = toile.vise(c);
            if s || self.choix == Some(j) { toile.g.rr(c.inset(1.0), 10.0, bl(0.10)); }
            toile.icone(cx, &Appli::sans_fenetre(e), R::new(c.x + 10.0, c.y + 8.0, 24.0, 24.0), s, 1.0);
            toile.g.txt(&e.nom, R::new(c.x + 46.0, c.y, c.w - 86.0, c.h), 13.0, 500, Al::G, bl(if s { 1.0 } else { 0.86 }));
            let (x, y) = (c.right() - 20.0, c.cy());
            if ep.iter().any(|x| meme_appli(x, e)) { coche_ronde(toile.g, x, y); } else { plus(toile.g, x, y, 4.5, bl(if s { 0.95 } else { 0.35 }), 1.5); }
            toile.pose(c, Action::Choisit(*rang));
        }
        ascenseur(toile.g, R::new(r.right() - 7.0, r.y + 58.0, 3.0, LIGNES as f32 * 40.0), self.defile as f32, LIGNES as f32, l.len() as f32, 18.0, 0.3);
    }
}

fn cle_trouvaille(t: &Trouvaille) -> String {
    match t.genre {
        Genre::Dossier => "type:dossier".into(),
        Genre::Reglage => "type:reglage".into(),
        Genre::Fichier => cle_fichier(&t.ep.chemin),
        Genre::Appli => cle_epingle(&t.ep)
    }
}
/// Une page de Paramètres porte l'icône de Paramètres.
fn source_icone(t: &Trouvaille) -> Epingle {
    if t.genre != Genre::Reglage { return t.ep.clone(); }
    Epingle { aumid: "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel".into(), ..Default::default() }
}
unsafe fn titre(toile: &mut Toile<'_, Action>, t: &str, x: f32, y: f32) { toile.g.txt(t, R::new(x, y, 220.0, 20.0), 12.0, 600, Al::G, bl(0.55)); }
unsafe fn rien(toile: &mut Toile<'_, Action>, cx: &Contexte, r: R) {
    let t = if cx.releves.catalogue.lock().unwrap().is_empty() { "Lecture des applis…" } else { "Aucune appli trouvée" };
    toile.g.txt(t, r, 12.5, 500, Al::C, bl(0.55));
}
unsafe fn bouton_toutes(toile: &mut Toile<'_, Action>, r: R, y: f32, t: &str) {
    let w = toile.g.largeur(t, 12.0, 600) + 24.0;
    toile.bouton(R::new(r.right() - 18.0 - w, y - 3.0, w, 26.0), t, &LIEN, false, Action::Toutes);
}
/// Applis, puis dossiers et fichiers récents côte à côte.
unsafe fn recents(toile: &mut Toile<'_, Action>, cx: &Contexte, r: R, mut y: f32) {
    let q = cx.releves.recents.lock().unwrap().clone();
    titre(toile, if q.applis.is_empty() { "Récents" } else { "Applis récentes" }, r.x + 24.0, y);
    bouton_toutes(toile, r, y, "Toutes les applis  ›");
    y += 26.0;
    if !q.lu { toile.g.txt("Lecture…", R::new(r.x, y + 10.0, r.w, 40.0), 12.5, 500, Al::C, bl(0.55)); return; }
    if !q.applis.is_empty() {
        let w = (r.w - 32.0) / 8.0;
        for (i, e) in q.applis.iter().take(8).enumerate() {
            let c = R::new(r.x + 16.0 + i as f32 * w, y, w, CASES - 2.0);
            let ouverte = cx.applis.ouv.iter().any(|o| epingle_de(o).is_some_and(|x| meme_appli(&x, e)));
            tuile_appli(toile, cx, &Appli::sans_fenetre(e), c, &RANGEE, ouverte);
            toile.pose(c, Action::Lance(e.clone()));
        }
        y += 86.0;
    }
    let w = (r.w - 40.0) / 2.0;
    let rangs = ((r.bottom() - 62.0 - y - 26.0) / 40.0).max(0.0) as usize;
    if rangs == 0 { return; }
    let colonnes = [("Dossiers récents", &q.dossiers, "Aucun dossier récent"), ("Fichiers récents", &q.fichiers, "Aucun fichier récent")];
    for (k, (t, l, vide)) in colonnes.into_iter().enumerate() {
        let x = r.x + 16.0 + k as f32 * (w + 8.0);
        titre(toile, t, x + 8.0, y);
        if l.is_empty() { toile.g.txt(vide, R::new(x + 8.0, y + 26.0, w - 16.0, 34.0), 12.0, 500, Al::G, bl(0.4)); }
        for (i, (e, quand)) in l.iter().take(rangs).enumerate() {
            let c = R::new(x, y + 26.0 + i as f32 * 40.0, w, 40.0);
            let s = toile.vise(c);
            if s { toile.g.rr(c.inset(1.5), 10.0, bl(0.12)); }
            let a = Appli { cle: if k == 0 { "type:dossier".into() } else { cle_fichier(&e.chemin) }, ..Appli::sans_fenetre(e) };
            toile.icone(cx, &a, R::new(c.x + 9.0, c.y + 9.0, 22.0, 22.0), s, if s { 1.0 } else { 0.85 });
            toile.g.txt(&e.nom, R::new(c.x + 41.0, c.y, c.w - 112.0, c.h), 12.5, 500, Al::G, bl(if s { 1.0 } else { 0.86 }));
            toile.g.txt(&depuis(*quand), R::new(c.right() - 76.0, c.y, 66.0, c.h), 11.0, 500, Al::D, bl(0.42));
            toile.pose(c, Action::Lance(e.clone()));
        }
    }
}

/// Cotes d'une grande icône avec son nom : haut de l'icône, puis marge, haut et taille du texte, et opacités (survol, texte au repos).
pub struct Tuile { icone: f32, marge: f32, texte: f32, taille: f32, fond: f32, clair: f32 }
/// Rangées de huit, dans Démarrer.
pub const RANGEE: Tuile = Tuile { icone: 9.0, marge: 4.0, texte: 47.0, taille: 10.5, fond: 0.10, clair: 0.78 };
/// Contenu d'un groupe.
pub const GRILLE: Tuile = Tuile { icone: 11.0, marge: 5.0, texte: 49.0, taille: 11.0, fond: 0.11, clair: 0.80 };
/// Dessine la tuile et rend vrai si la souris est dessus. `active` : l'appli tourne, son icône est en couleur.
pub unsafe fn tuile_appli(toile: &mut Toile<'_, Action>, cx: &Contexte, a: &Appli, c: R, st: &Tuile, active: bool) -> bool {
    let s = toile.vise(c);
    if s { toile.g.rr(c.inset(2.0), 12.0, bl(st.fond)); }
    let vive = s || active;
    toile.icone(cx, a, R::new(c.cx() - 16.0, c.y + st.icone, 32.0, 32.0), vive, if vive { 1.0 } else { 0.75 });
    toile.g.txt(&a.nom, R::new(c.x + st.marge, c.y + st.texte, c.w - 2.0 * st.marge, 18.0), st.taille, 500, Al::C, bl(if s { 1.0 } else { st.clair }));
    s
}
