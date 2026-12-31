//! Ce que montre la galerie : fonds, vitrines en ligne, et réglages. Ne change rien, sauf le défilement qu'elle borne.
use super::{atelier::Atelier, biblio::*, catalogue::Source, galerie::*};
use crate::socle::formats::*;
use crate::systeme::image::arrondie;
use crate::dessin::{controles::*, gfx::*, pictos::*};

/// Taille de la galerie, et place autour pour son ombre.
pub const L: f32 = 1000.0;
pub const H: f32 = 704.0;
pub const O: f32 = 18.0;
/// Grille : colonnes, taille d'une case, et écart entre deux lignes.
const COL: usize = 3;
const CASE: (f32, f32) = (212.0, 119.0);
pub const PAS: f32 = 156.0;
/// Bas de l'en-tête, et haut des réglages communs.
const HAUT: f32 = 64.0;
const BAS: f32 = 566.0;
/// Ligne des filtres, et champ de recherche en ligne.
const FILTRE: f32 = 36.0;
const RECHERCHE: f32 = 48.0;
/// Images par seconde proposées aux fonds ASCII.
const CADENCES_ASCII: [u32; 3] = [15, 30, 60];

// ---- curseurs ----
pub const FORCE: u8 = 0;
pub const LUMIERE: u8 = 1;
pub const COULEURS: u8 = 2;
pub const FLOU: u8 = 3;
const VITESSE: u8 = 4;
pub const TAILLE: u8 = 5;
pub const INTENSITE: u8 = 6;
pub const SON: u8 = 9;

type T<'a> = Toile<'a, Q>;
unsafe fn puce(t: &mut T<'_>, r: R, nom: &str, on: bool, q: Q) { t.bouton(r, nom, &PUCE, on, q); }
/// Titre, et des puces de même largeur dessous.
unsafe fn rang(t: &mut T<'_>, x: f32, y: f32, titre: &str, larg: f32, l: Vec<(String, bool, Q)>) {
    t.g.txt(titre, R::new(x, y, larg, 18.0), 11.0, 600, Al::G, bl(0.5));
    let c = (larg - (l.len() as f32 - 1.0) * 5.0) / l.len() as f32;
    for (i, (nom, on, q)) in l.into_iter().enumerate() { puce(t, R::new(x + i as f32 * (c + 5.0), y + 21.0, c, 27.0), &nom, on, q); }
}
unsafe fn curseur(t: &mut T<'_>, (x, y, larg): (f32, f32, f32), titre: &str, v: f32, texte: &str, n: u8) {
    t.g.txt(titre, R::new(x, y, larg, 16.0), 11.5, 500, Al::G, bl(0.75));
    t.g.txt(texte, R::new(x, y, larg, 16.0), 11.5, 600, Al::D, bl(0.9));
    let (r, q) = (R::new(x, y + 16.0, larg, 18.0), Q::Curseur(n));
    glissiere(t.g, r, v, t.vise(r) || t.tire(&q), true);
    t.pose(r, q);
}
fn pour_cent(v: f32) -> String { format!("{:.0} %", v * 100.0) }

pub unsafe fn peint(t: &mut T<'_>, e: &mut Etat, a: &Atelier) {
    let r = R::new(O, O, L, H);
    for k in 1..=6 { let k = k as f32; t.g.rr(R::new(r.x - k * 2.0, r.y - k, r.w + k * 4.0, r.h + k * 3.2), 20.0 + k * 2.0, gris(0.0, 0.045)); }
    t.g.rr(r, 20.0, gris(0.045, 1.0));
    t.g.bord(r.inset(0.5), 19.5, bl(0.13), 1.0);
    entete(t, e, r, a);
    let cote = R::new(r.x + 708.0, r.y + HAUT, 268.0, BAS - HAUT);
    match e.onglet {
        MA_GALERIE => { grille(t, e, r, a); reglages(t, e, cote, a); }
        n => { vitrine(t, e, r, a); if n == WORKSHOP { guide_workshop(t, cote); } else { guide_en_ligne(t, cote); } }
    }
    arrivee(t, r);
    t.g.trait_((r.x + 24.0, r.y + BAS), (r.right() - 24.0, r.y + BAS), bl(0.09), 1.0);
    communs(t, R::new(r.x + 24.0, r.y + BAS + 10.0, r.w - 48.0, H - BAS - 20.0), &a.b);
}
unsafe fn entete(t: &mut T<'_>, e: &Etat, r: R, a: &Atelier) {
    t.g.txt("Fonds animés", R::new(r.x + 24.0, r.y + 16.0, 200.0, 30.0), 18.0, 650, Al::G, bl(0.98));
    let etat = match (a.actif, a.pause) {
        (false, _) => "Éteint".into(),
        (_, 1) => "En pause : une fenêtre couvre l'écran".into(),
        (_, 2) => "En pause : économie de batterie".into(),
        (_, 3) => "En pause : session verrouillée".into(),
        _ => format!("Actif · {} images/s", a.ips),
    };
    t.g.txt(&etat, R::new(r.right() - 440.0, r.y + 18.0, 270.0, 28.0), 12.0, 500, Al::D, bl(0.5));
    for (k, n) in ["Ma galerie", "Workshop", "En ligne"].into_iter().enumerate() {
        puce(t, R::new(r.x + 160.0 + k as f32 * 100.0, r.y + 18.0, 94.0, 28.0), n, e.onglet == k as u8, Q::Onglet(k as u8));
    }
    let i = R::new(r.right() - 156.0, r.y + 20.0, 46.0, 24.0);
    interrupteur(t.g, i, a.actif, &INTER_GALERIE);
    t.pose(i, Q::Allume);
    for (k, q) in [Q::Reduit, Q::Ferme].into_iter().enumerate() {
        let c = R::new(r.right() - 88.0 + k as f32 * 36.0, r.y + 16.0, 32.0, 32.0);
        if t.vise(c) { t.g.rr(c, 10.0, bl(0.14)); }
        if q == Q::Ferme { croix(t.g, c.cx(), c.cy(), 5.0, bl(0.85), 1.5); } else { t.g.trait_((c.cx() - 5.0, c.cy()), (c.cx() + 5.0, c.cy()), bl(0.85), 1.5); }
        t.pose(c, q);
    }
}

// ---- cases ----
/// Grille qui défile, sous `haut`.
struct Grille { vue: R, lignes: f32 }
impl Grille {
    unsafe fn ouvre(t: &T<'_>, e: &mut Etat, r: R, haut: f32, n: usize) -> Grille {
        let g = Grille { vue: R::new(r.x + 20.0, r.y + haut, 676.0, BAS - haut - 8.0), lignes: n.div_ceil(COL) as f32 };
        e.defile = e.defile.clamp(0.0, (g.lignes * PAS - g.vue.h).max(0.0));
        t.g.rogne(g.vue);
        g
    }
    /// Case `k`, et sa partie visible : elle seule répond à la souris. None si elle est hors de vue.
    fn case(&self, k: usize, defile: f32) -> Option<(R, R)> {
        let c = R::new(self.vue.x + 4.0 + (k % COL) as f32 * (CASE.0 + 11.0), self.vue.y + 3.0 + (k / COL) as f32 * PAS - defile, CASE.0, CASE.1);
        if c.bottom() + 30.0 < self.vue.y || c.y > self.vue.bottom() { return None; }
        let (y0, y1) = (c.y.max(self.vue.y), (c.bottom() + 26.0).min(self.vue.bottom()));
        Some((c, R::new(c.x, y0, c.w, y1 - y0)))
    }
    unsafe fn ferme(self, t: &T<'_>, defile: f32) {
        t.g.derogne();
        ascenseur(t.g, R::new(self.vue.x + 678.0, self.vue.y, 3.0, self.vue.h), defile, self.vue.h, self.lignes * PAS, 0.0, 0.25);
    }
}
unsafe fn grille(t: &mut T<'_>, e: &mut Etat, r: R, a: &Atelier) {
    // filtres, et recherche en tapant directement
    let y = r.y + HAUT + 2.0;
    for (k, n) in ["Tout", "ASCII", "Réactifs", "Vidéos", "Images"].into_iter().enumerate() {
        puce(t, R::new(r.x + 24.0 + k as f32 * 78.0, y, 72.0, 27.0), n, e.genre == k as u8, Q::Genre(k as u8));
    }
    let vide = e.texte.vide();
    let c = R::new(r.x + 24.0 + 5.0 * 78.0 + 6.0, y, 676.0 - 5.0 * 78.0 - 22.0, 27.0);
    t.g.rr(c, 13.5, bl(if vide { 0.05 } else { 0.14 }));
    t.g.txt(
        if vide { "Tape pour chercher" } else { &e.texte.texte }, R::new(c.x + 13.0, c.y, c.w - 24.0, c.h), 11.5, 500, Al::G,
        bl(if vide { 0.4 } else { 0.95 })
    );
    let cherche = sans_accent(&e.texte.texte);
    let vus: Vec<&Fond> = a.b.liste.iter().filter(|f| (e.genre == 0 || genre(f) == e.genre) && (vide || sans_accent(&f.nom).contains(&cherche))).collect();
    let g = Grille::ouvre(t, e, r, HAUT + FILTRE, vus.len() + 1);
    let choix = e.choix(a);
    if let Some((c, zone)) = g.case(0, e.defile) { case_ajoute(t, c, zone); }
    for (k, f) in vus.into_iter().enumerate() { if let Some((c, zone)) = g.case(k + 1, e.defile) { case_fond(t, e, c, zone, f, f.chemin == choix, g.vue.y); } }
    g.ferme(t, e.defile);
}
unsafe fn case_ajoute(t: &mut T<'_>, c: R, zone: R) {
    let s = t.vise(zone);
    t.g.rr(c, 14.0, bl(if s { 0.12 } else { 0.05 }));
    t.g.bord(c.inset(0.75), 13.5, bl(if s { 0.5 } else { 0.22 }), 1.4);
    plus(t.g, c.cx(), c.cy() - 12.0, 9.0, bl(0.9), 2.0);
    t.g.txt("Dépose tes fichiers ici", R::new(c.x, c.cy() + 6.0, c.w, 20.0), 12.0, 600, Al::C, bl(0.9));
    t.g.txt("vidéo, GIF, image, dossier", R::new(c.x, c.cy() + 23.0, c.w, 18.0), 10.5, 500, Al::C, bl(0.45));
    t.pose(zone, Q::Ajoute);
}
/// `haut` : la croix ne se montre pas au-dessus, elle serait coupée.
unsafe fn case_fond(t: &mut T<'_>, e: &mut Etat, c: R, zone: R, f: &Fond, choisi: bool, haut: f32) {
    let s = t.vise(zone);
    let v = e.vignettes.entry(f.chemin.clone()).or_insert_with(|| vignette(&f.chemin).map(|i| arrondie(i, 20.0)));
    match v {
        Some(i) => t.g.image(graine_px(f.chemin.as_bytes()) ^ 0x51, i, c, if f.erreur.is_empty() { 1.0 } else { 0.35 }),
        None => t.g.rr(c, 13.0, bl(0.07))
    }
    if choisi { t.g.bord(c.inset(-2.0), 15.0, bl(0.98), 2.4); } else if s { t.g.bord(c.inset(0.5), 13.0, bl(0.45), 1.2); }
    t.g.txt(&f.nom, R::new(c.x + 2.0, c.bottom() + 5.0, c.w - 60.0, 20.0), 12.0, if choisi { 650 } else { 500 }, Al::G, bl(if choisi { 1.0 } else { 0.8 }));
    let quoi = match genre(f) { _ if !f.erreur.is_empty() => "illisible".to_string(), 1 => "ascii".into(), 2 => "réactif".into(), _ => ext(&f.chemin) };
    t.g.txt(&quoi, R::new(c.right() - 62.0, c.bottom() + 5.0, 60.0, 20.0), 10.5, 500, Al::D, bl(0.42));
    t.pose(zone, Q::Prend(f.chemin.clone()));
    let x = R::new(c.right() - 32.0, c.y + 7.0, 25.0, 25.0);
    if !s || f.scene().is_some() || x.y <= haut { return; }
    t.g.rond(x.cx(), x.cy(), 12.0, gris(0.0, if t.vise(x) { 0.95 } else { 0.65 }));
    croix(t.g, x.cx(), x.cy(), 4.0, bl(0.95), 1.5);
    t.pose(x, Q::Retire(f.chemin.clone()));
}
/// Workshop ou banques en ligne : mêmes cases que la galerie.
unsafe fn vitrine(t: &mut T<'_>, e: &mut Etat, r: R, a: &Atelier) {
    let c = cat().lock().unwrap();
    let ligne = e.onglet == EN_LIGNE;
    let mut haut = HAUT;
    if ligne { champ(t, R::new(r.x + 24.0, r.y + HAUT + 2.0, 552.0, 36.0), &c.texte.texte); haut += RECHERCHE; }
    let l = if ligne { &c.res } else { &c.workshop };
    let (suite, occupe, erreur) = (c.suite && ligne, c.occupe && ligne, c.erreur.as_deref().filter(|_| ligne));
    if l.is_empty() && !suite {
        let m = if occupe || (!ligne && !c.lu) { "Recherche…" } else if let Some(e) = erreur { e }
            else if ligne { "Écris un mot et appuie sur Entrée" }
            else if !c.steam { "Wallpaper Engine n'est pas installé sur ce PC" } else { "Aucun fond vidéo parmi tes abonnements" };
        t.g.txt(m, R::new(r.x + 24.0, r.y + haut + 120.0, 660.0, 40.0), 13.5, 500, Al::C, bl(0.6));
        return;
    }
    if let Some(e) = erreur { t.g.txt(e, R::new(r.x + 24.0, r.y + BAS - 26.0, 660.0, 18.0), 11.5, 600, Al::G, bl(0.8)); }
    let g = Grille::ouvre(t, e, r, haut, l.len() + suite as usize);
    for (k, i) in l.iter().enumerate() {
        let Some((q, zone)) = g.case(k, e.defile) else { continue };
        let s = t.vise(zone);
        match c.vig.get(&i.id) {
            Some(v) => t.g.image_ou(graine_px(i.id.as_bytes()) ^ 0xA7, || arrondie(v.clone(), 20.0), q, 1.0),
            None => t.g.rr(q, 13.0, bl(0.07))
        }
        if let Some(p) = c.cours.get(&i.id) {
            t.g.rr(q, 13.0, gris(0.0, 0.55));
            avancement(t.g, R::new(q.x + 26.0, q.cy() - 3.0, q.w - 52.0, 6.0), p.max(0.001), 0.25, 0.98);
        } else if s { t.g.bord(q.inset(0.5), 13.0, bl(0.6), 1.4); }
        t.g.txt(&i.titre, R::new(q.x + 2.0, q.bottom() + 5.0, q.w - 66.0, 20.0), 12.0, 500, Al::G, bl(0.85));
        // déjà dans la galerie
        let pris = a.b.liste.iter().any(|f| f.chemin == i.fichier || (!i.credit.is_empty() && f.credit == i.credit && f.nom == i.titre));
        t.g.txt(
            if pris { "ajouté" } else { &i.detail }, R::new(q.right() - 68.0, q.bottom() + 5.0, 66.0, 20.0), 10.5, if pris { 650 } else { 500 },
            Al::D, bl(if pris { 0.85 } else { 0.42 })
        );
        t.pose(zone, Q::Trouve(Box::new(i.clone())));
    }
    if let Some((q, zone)) = g.case(l.len(), e.defile).filter(|_| suite) {
        t.g.rr(q, 14.0, bl(if t.vise(zone) { 0.12 } else { 0.05 }));
        t.g.txt(if occupe { "Recherche…" } else { "Voir la suite" }, q, 13.0, 600, Al::C, bl(0.9));
        t.pose(zone, Q::Suite);
    }
    g.ferme(t, e.defile);
}
unsafe fn champ(t: &mut T<'_>, c: R, texte: &str) {
    let vide = texte.is_empty();
    t.g.rr(c, 12.0, bl(0.10));
    t.g.bord(c.inset(0.5), 11.5, bl(0.22), 1.0);
    let m = if vide { "Chercher (en anglais de préférence) : ocean, storm, aurora, city night…" } else { texte };
    t.g.txt(m, R::new(c.x + 14.0, c.y, c.w - 28.0, c.h), 13.0, 500, Al::G, bl(if vide { 0.4 } else { 0.97 }));
    let x = if vide { 0.0 } else { t.g.largeur(texte, 13.0, 500).min(c.w - 30.0) + 1.0 };
    t.g.rr(R::new(c.x + 13.0 + x, c.y + 10.0, 1.5, 16.0), 0.7, bl(0.8));
    t.pose(c, Q::Champ);
    puce(t, R::new(c.right() + 9.0, c.y, 97.0, 36.0), "Chercher", !vide, Q::Cherche);
}
/// Une vidéo vient d'arriver dans Téléchargements.
unsafe fn arrivee(t: &mut T<'_>, r: R) {
    let Some(f) = cat().lock().unwrap().recus.first().cloned() else { return };
    let c = R::new(r.x + 24.0, r.y + BAS - 58.0, 660.0, 46.0);
    t.g.rr(c, 14.0, gris(0.16, 1.0));
    t.g.bord(c.inset(0.5), 13.5, bl(0.3), 1.0);
    t.pose(c, Q::Champ);
    let n = std::path::Path::new(&f).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    t.g.txt(&format!("Téléchargé : {n}"), R::new(c.x + 16.0, c.y, c.w - 250.0, c.h), 12.5, 600, Al::G, bl(0.95));
    puce(t, R::new(c.right() - 222.0, c.y + 8.0, 120.0, 30.0), "Mettre en fond", true, Q::Garde(f.clone()));
    puce(t, R::new(c.right() - 96.0, c.y + 8.0, 84.0, 30.0), "Ignorer", false, Q::Ignore(f));
}

// ---- colonne de droite ----
/// Texte ligne après ligne : `y` avance tout seul.
struct Colonne { r: R, y: f32 }
impl Colonne {
    unsafe fn titre(&mut self, t: &mut T<'_>, m: &str) { t.g.txt(m, R::new(self.r.x, self.y, self.r.w, 20.0), 14.5, 650, Al::G, bl(0.97)); self.y += 28.0; }
    unsafe fn lignes(&mut self, t: &mut T<'_>, l: &[&str]) {
        for m in l { t.g.txt(m, R::new(self.r.x, self.y, self.r.w, 20.0), 11.5, 500, Al::G, bl(0.6)); self.y += 18.0; }
    }
    unsafe fn petit(&mut self, t: &mut T<'_>, l: &[&str]) {
        for m in l { t.g.txt(m, R::new(self.r.x, self.y, self.r.w, 18.0), 10.5, 500, Al::G, bl(0.42)); self.y += 16.0; }
    }
    /// Trois puces côte à côte.
    unsafe fn trois(&mut self, t: &mut T<'_>, h: f32, l: [(&str, bool, Q); 3]) {
        let w = (self.r.w - 10.0) / 3.0;
        for (k, (n, on, q)) in l.into_iter().enumerate() { puce(t, R::new(self.r.x + k as f32 * (w + 5.0), self.y, w, h), n, on, q); }
        self.y += h;
    }
}
const STEAM: &str = "steam://openurl/https://steamcommunity.com/workshop/browse/?appid=431960&requiredtags%5B%5D=Video";
unsafe fn guide_workshop(t: &mut T<'_>, r: R) {
    let (n, autres) = { let e = cat().lock().unwrap(); (e.workshop.len(), e.autres) };
    let s = |n: usize| if n > 1 { "s" } else { "" };
    let mut c = Colonne { r, y: r.y };
    c.titre(t, "Tes fonds du Workshop");
    c.lignes(t, &[&format!("{n} lisible{} ici, sans Wallpaper Engine.", s(n))]);
    if autres > 0 { c.lignes(t, &[&format!("{autres} autre{} : scènes, web ou applis,", s(autres)), "que seul Wallpaper Engine sait afficher."]); }
    c.lignes(t, &["", "Abonne-toi à un fond de type « Video » :", "une fois téléchargé par Steam, il apparaît ici."]);
    let y = c.y + 12.0;
    puce(t, R::new(r.x, y, r.w, 32.0), "Parcourir le Workshop dans Steam", false, Q::Site(STEAM));
    puce(t, R::new(r.x, y + 40.0, r.w, 32.0), "Actualiser", false, Q::Relit);
}
unsafe fn guide_en_ligne(t: &mut T<'_>, r: R) {
    let s = cat().lock().unwrap().source;
    let mut c = Colonne { r, y: r.y };
    c.titre(t, "Banques libres");
    c.trois(t, 28.0, [("NASA", Source::Nasa), ("Wikimedia", Source::Wikimedia), ("Wallhaven", Source::Wallhaven)].map(|(n, v)| (n, s == v, Q::Source(v))));
    c.y += 10.0;
    c.lignes(t, match s {
        Source::Nasa => &["Vidéos de l'espace et de la Terre,", "dans le domaine public."],
        Source::Wikimedia => &["Vidéos sous licence libre. L'auteur est", "gardé avec le fond."],
        Source::Wallhaven => &["Images fixes, à animer avec les effets", "de souris. Usage personnel."],
    });
    c.lignes(t, &[""]);
    c.titre(t, "Sites de la communauté");
    c.lignes(t, &["Ils s'ouvrent dans ton navigateur. Laisse", "la galerie ouverte : une vidéo téléchargée", "te sera proposée ici."]);
    c.y += 8.0;
    c.trois(
        t, 30.0,
        [
            ("MoeWalls", "https://moewalls.com"), ("MotionBGs", "https://motionbgs.com"), ("DesktopHut", "https://www.desktophut.com")
        ].map(|(n, u)| (n, false, Q::Site(u)))
    );
    c.y += 12.0;
    c.petit(t, &["Beaucoup reprennent des animes ou des jeux :", "pour toi seulement. Attention aux publicités."]);
}
/// Réglages du fond choisi.
unsafe fn reglages(t: &mut T<'_>, e: &Etat, r: R, a: &Atelier) {
    let c = e.choix(a);
    let Some(f) = a.b.fond(&c) else { return };
    let (ascii, souris) = (f.ascii().is_some(), a.b.souris);
    t.g.txt(&f.nom, R::new(r.x, r.y, r.w - 80.0, 24.0), 14.5, 650, Al::G, bl(0.97));
    puce(t, R::new(r.right() - 74.0, r.y, 74.0, 24.0), "Par défaut", false, Q::Defaut);
    let mut y = r.y + 32.0;
    if !f.credit.is_empty() { t.g.txt(&f.credit, R::new(r.x, y - 6.0, r.w, 16.0), 10.5, 500, Al::G, bl(0.45)); y += 14.0; }
    if !f.erreur.is_empty() { t.g.txt(&f.erreur, R::new(r.x, y - 4.0, r.w, 18.0), 11.0, 600, Al::G, bl(0.85)); y += 18.0; }
    t.g.txt(if souris { "Réagit à la souris" } else { "Réagit à la souris (coupé en bas à droite)" }, R::new(r.x, y, r.w, 18.0), 11.0, 600, Al::G, bl(0.5));
    let w = (r.w - 5.0) / 2.0;
    for (i, (n, on)) in [("Profondeur", f.parallaxe), ("Ondes d'eau", f.ondes), ("Lampe", f.halo), ("Traînée", f.trainee)].into_iter().enumerate() {
        puce(t, R::new(r.x + (i % 2) as f32 * (w + 5.0), y + 21.0 + (i / 2) as f32 * 32.0, w, 27.0), n, on && souris, Q::Effet(i as u8));
    }
    y += 92.0;
    let effets = if ascii {
        (INTENSITE, "Intensité", f.intensite / 2.0, pour_cent(f.intensite))
    } else { (FORCE, "Force des effets", f.force / 2.0, pour_cent(f.force)) };
    let trait_fin = if ascii {
        (TAILLE, "Taille des caractères", (f.taille - 0.5) / 1.5, pour_cent(f.taille))
    } else { (FLOU, "Flou", f.flou, pour_cent(f.flou)) };
    let couleurs = if f.saturation < 0.01 { "Noir et blanc".into() } else { pour_cent(f.saturation) };
    for (n, titre, v, x) in [
        effets, (LUMIERE, "Luminosité", f.lumiere / 1.5, pour_cent(f.lumiere)), (COULEURS, "Couleurs", f.saturation / 2.0, couleurs), trait_fin,
        (VITESSE, "Vitesse", (f.vitesse - 0.25) / 1.75, format!("× {}", virg(f.vitesse as f64, 2))),
    ] { curseur(t, (r.x, y, r.w), titre, v, &x, n); y += 41.0; }
    y += 2.0;
    if f.scene().is_some() || ext(&f.chemin) == "hlsl" { teintes(t, f, r, y, ascii); }
    else {
        let l = [("remplir", "Remplir"), ("ajuster", "Ajuster"), ("etirer", "Étirer")].map(|(n, m)| (m.to_string(), f.cadrage == n, Q::Cadre(n)));
        rang(t, r.x, y, "Cadrage", r.w, l.to_vec());
    }
    y += 58.0;
    if ascii {
        rang(t, r.x, y, "Images par seconde des fonds ASCII", r.w, CADENCES_ASCII.map(|k| (k.to_string(), a.b.ascii_s == k, Q::AsciiS(k))).to_vec());
        y += 54.0;
    }
    let l = a.noms_ecrans();
    if l.len() < 2 { return; }
    let tous = ("Tous".to_string(), e.ecran.is_none(), Q::Ecran(None));
    let l = l.into_iter().take(3).enumerate().map(|(i, n)| (format!("Écran {}", i + 1), e.ecran.as_ref() == Some(&n), Q::Ecran(Some(n))));
    rang(t, r.x, y, "Appliquer à", r.w, std::iter::once(tous).chain(l).collect());
}
unsafe fn teintes(t: &mut T<'_>, f: &Fond, r: R, y: f32, ascii: bool) {
    t.g.txt(if ascii { "Teinte (blanc : couleurs d'origine)" } else { "Teinte" }, R::new(r.x, y, r.w, 18.0), 11.0, 600, Al::G, bl(0.5));
    for (i, v) in TEINTES.iter().enumerate() {
        let c = R::new(r.x + i as f32 * 40.0, y + 20.0, 32.0, 32.0);
        t.g.rond(c.cx(), c.cy(), 11.0, Couleur { r: v[0], g: v[1], b: v[2], a: 1.0 });
        if f.teinte == i { t.g.cercle(c.cx(), c.cy(), 14.5, bl(0.95), 1.8); }
        t.pose(c, Q::Teinte(i));
    }
}
/// En bas : ce qui vaut pour tous les fonds.
unsafe fn communs(t: &mut T<'_>, r: R, b: &Biblio) {
    let c = (r.w - 2.0 * 22.0) / 3.0;
    let x = |k: usize| r.x + k as f32 * (c + 22.0);
    let deux = |a: &str, b: &str, v: bool, q: fn(bool) -> Q| vec![(a.to_string(), v, q(true)), (b.to_string(), !v, q(false))];
    rang(t, x(0), r.y, "Images par seconde", c, [15, 30, 60, 120].map(|n| (n.to_string(), b.images_s == n, Q::Images(n))).to_vec());
    rang(t, x(1), r.y, "Fenêtre agrandie (en plein écran : toujours en pause)", c, deux("Mettre en pause", "Continuer", b.pause_agrandie, Q::Agrandie));
    rang(
        t, x(2), r.y, "Sur batterie", c,
        [(0, "Continuer"), (1, "Ralentir"), (2, "Pause")].map(|(i, m)| (m.to_string(), b.batterie == i, Q::Batterie(i))).to_vec()
    );
    let y = r.y + 60.0;
    rang(
        t, x(0), y, "Changer de fond", c,
        [(0, "Jamais"), (10, "10 min"), (30, "30 min"), (60, "1 h")].map(|(n, m)| (m.to_string(), b.rotation_min == n, Q::Rotation(n))).to_vec()
    );
    curseur(t, (x(1), y + 2.0, c), "Son des vidéos", b.volume, &if b.volume <= 0.0 { "Muet".to_string() } else { pour_cent(b.volume) }, SON);
    rang(t, x(2), y, "Effets de souris, pour tous les fonds", c, deux("Activés", "Désactivés", b.souris, Q::Souris));
}
