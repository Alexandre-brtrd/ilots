//! Petits menus sans état, ou presque : limites des IA, agenda, batterie, applis cachées, presse-papiers.
use super::*;
use crate::socle::formats::*;
use crate::systeme::zone_cachee;
use crate::releves::{ia::Usage, presse::{self, Genre, Item}};
use crate::dessin::pictos::*;

// ---- limites des IA ----
fn haut_ia(u: &Usage) -> f32 { (if u.fenetres.is_empty() { 60.0 } else { 178.0 }) + if u.tokens.is_some() { 24.0 } else { 0.0 } }
pub fn taille_ia(cx: &Contexte) -> (f32, f32) { (340.0, 70.0 + cx.releves.ia.lock().unwrap().iter().map(haut_ia).sum::<f32>().max(48.0)) }
pub unsafe fn ia(toile: &mut Toile<'_, Action>, cx: &Contexte, r: R) {
    let l = cx.releves.ia.lock().unwrap().clone();
    let mut y = r.y + 12.0;
    if l.is_empty() { toile.g.txt("Aucune IA active dans le dossier « ia »", R::new(r.x, y, r.w, 48.0), 12.5, 500, Al::C, bl(0.6)); }
    for (i, u) in l.iter().enumerate() {
        let c = R::new(r.x, y, r.w, haut_ia(u));
        if i > 0 { toile.g.trait_((r.x + 20.0, y), (r.right() - 20.0, y), bl(0.09), 1.0); }
        if l.len() > 1 && toile.vise(c) { toile.g.rr(R::new(c.x + 6.0, c.y + 2.0, c.w - 12.0, c.h - 4.0), 12.0, bl(0.05)); }
        toile.pose(c, if u.ouvrir.is_empty() { Action::Rien } else { Action::Ouvre(u.ouvrir.clone()) });
        usage(toile.g, c, u);
        y += c.h;
    }
    let c = R::new(r.x + 14.0, r.bottom() - 52.0, r.w - 28.0, 38.0);
    toile.bouton(c, "", &LARGE, false, Action::Terminal);
    pictogramme(toile.g, 15, R::new(c.x + 12.0, c.cy() - 9.0, 18.0, 18.0), false, 0.95);
    toile.g.txt("Lancer Claude Code", R::new(c.x + 40.0, c.y, c.w - 60.0, c.h), 12.5, 600, Al::G, bl(0.95));
}
unsafe fn usage(g: &mut Gfx, r: R, u: &Usage) {
    let (x, y) = (r.x, r.y);
    g.txt(&u.nom, R::new(x + 20.0, y + 6.0, 150.0, 22.0), 14.0, 600, Al::G, bl(0.96));
    if let Some(t) = u.releve.filter(|_| !u.fenetres.is_empty()) {
        let d = epoch() - t;
        let t = if d < 90 { "à l’instant".into() } else { format!("relevé il y a {}", duree(d)) };
        g.txt(&t, R::new(x + 140.0, y + 6.0, r.w - 160.0, 22.0), 11.0, 500, Al::D, bl(0.45));
    }
    if u.fenetres.is_empty() { g.txt(&u.aide, R::new(x + 20.0, y + 30.0, r.w - 40.0, 20.0), 11.5, 500, Al::G, bl(0.55)); }
    else if !u.note.is_empty() { g.txt(&u.note, R::new(x + 20.0, y + 25.0, r.w - 40.0, 18.0), 11.0, 500, Al::G, bl(0.5)); }
    let n = u.fenetres.len().min(4);
    for (j, f) in u.fenetres.iter().take(4).enumerate() {
        let cl = (r.w - 24.0) / n as f32;
        let c = R::new(x + 12.0 + j as f32 * cl, y + 50.0, cl, 130.0);
        anneau(g, c.cx(), c.y + 42.0, (cl / 2.0 - 10.0).min(38.0), 7.0, f.pct);
        g.txt(
            &f.pct.map(|v| format!("{v:.0} %")).unwrap_or("–".into()), R::new(c.x, c.y + 26.0, cl, 32.0), if n > 2 { 15.0 } else { 18.0 }, 700, Al::C,
            bl(0.98)
        );
        g.txt(&f.nom, R::new(c.x, c.y + 87.0, cl, 18.0), 12.5, 600, Al::C, bl(0.9));
        let s = match (f.pct, f.raz) {
            (Some(_), Some(z)) => format!("reprend dans {}", duree(z - epoch())),
            (None, Some(_)) => "déjà remis à zéro".into(),
            _ => String::new()
        };
        g.txt(&s, R::new(c.x, c.y + 104.0, cl, 16.0), 11.0, 500, Al::C, bl(0.5));
    }
    if let Some((e, s)) = u.tokens {
        let t = format!("Claude Code, 24 h : {} tokens envoyés, {} reçus", milliers(e), milliers(s));
        g.txt(&t, R::new(x + 20.0, r.bottom() - 24.0, r.w - 40.0, 18.0), 11.0, 500, Al::C, bl(0.5));
    }
}

// ---- agenda ----
pub unsafe fn agenda(toile: &mut Toile<'_, Action>, r: R, mois: i32) {
    let t = heure();
    let m = t.wMonth as i32 - 1 + mois;
    let (a, m) = (t.wYear as i32 + m.div_euclid(12), m.rem_euclid(12));
    toile.pose(r, Action::Clic(Zone::Heure));
    let jour = format!("{} {} {}", JOURS[t.wDayOfWeek as usize], t.wDay, MOIS[t.wMonth as usize - 1]);
    toile.g.txt(&jour, R::new(r.x + 20.0, r.y + 12.0, r.w - 40.0, 28.0), 17.0, 600, Al::G, bl(0.97));
    toile.g.txt(&format!("{} {a}", MOIS[m as usize]), R::new(r.x + 20.0, r.y + 46.0, 170.0, 24.0), 12.5, 600, Al::G, bl(0.65));
    for (i, d) in [(-1, 58.0), (1, 30.0)] {
        let c = R::new(r.right() - d - 13.0, r.y + 45.0, 26.0, 26.0);
        let s = toile.vise(c);
        if s { toile.g.rond(c.cx(), c.cy(), 13.0, bl(0.12)); }
        pointe(toile.g, c.cx(), c.cy(), i as f32 * 2.3, 4.5, bl(if s { 1.0 } else { 0.75 }), 1.6);
        toile.pose(c, Action::Mois(i));
    }
    let w = (r.w - 32.0) / 7.0;
    for (i, j) in ["l", "m", "m", "j", "v", "s", "d"].iter().enumerate() {
        toile.g.txt(j, R::new(r.x + 16.0 + i as f32 * w, r.y + 76.0, w, 22.0), 11.0, 600, Al::C, bl(0.42));
    }
    let debut = jour_semaine(a, m + 1, 1);
    for j in 1..=jours_du_mois(a, m + 1) {
        let i = debut + j - 1;
        let c = R::new(r.x + 16.0 + (i % 7) as f32 * w, r.y + 100.0 + (i / 7) as f32 * 35.0, w, 34.0);
        let auj = mois == 0 && j == t.wDay as i32;
        if auj { toile.g.rond(c.cx(), c.cy(), 15.0, bl(0.96)); }
        toile.g.txt(&j.to_string(), c, 13.0, if auj { 700 } else { 500 }, Al::C, if auj { gris(0.04, 1.0) } else { bl(if i % 7 >= 5 { 0.5 } else { 0.88 }) });
    }
}

// ---- batterie ----
pub unsafe fn batterie(toile: &mut Toile<'_, Action>, cx: &Contexte, r: R) {
    let b = cx.releves.batterie.unwrap_or_default();
    toile.pose(r, Action::Clic(Zone::Batterie));
    toile.g.txt("Batterie", R::new(r.x + 20.0, r.y + 12.0, 120.0, 22.0), 14.0, 600, Al::G, bl(0.96));
    toile.g.txt(&format!("{} %", b.pct), R::new(r.right() - 110.0, r.y + 14.0, 90.0, 34.0), 24.0, 600, Al::D, bl(0.97));
    // branché sans charger : pleine, ou limite de charge réglée par le fabricant (GHelper, MyASUS...)
    let s = if b.charge { "En charge" } else if b.secteur && b.pct >= 99 { "Pleine, sur secteur" }
        else if b.secteur { "Sur secteur, charge en pause" } else { "Sur batterie" };
    toile.g.txt(s, R::new(r.x + 20.0, r.y + 34.0, r.w - 130.0, 18.0), 11.5, 500, Al::G, bl(0.55));
    avancement(toile.g, R::new(r.x + 20.0, r.y + 64.0, r.w - 40.0, 6.0), (b.pct as f32 / 100.0).max(1e-4), 0.15, 0.92);
    let watts = b.watts.filter(|_| b.charge || !b.secteur).map(|w| format!("{} W", virg(w.abs() as f64, 1)));
    let temps = b.temps.filter(|t| *t < 48 * 3600 && (b.charge || !b.secteur)).map(duree);
    let l = [(if b.charge { "Vitesse de recharge" } else { "Consommation" }, watts), (if b.secteur { "Temps avant 100 %" } else { "Temps restant" }, temps)];
    let w = (r.w - 40.0) / 2.0;
    for (i, (n, v)) in l.into_iter().enumerate() {
        let x = r.x + 20.0 + i as f32 * w;
        toile.g.txt(n, R::new(x, r.y + 82.0, w, 16.0), 11.0, 500, Al::G, bl(0.5));
        toile.g.txt(&v.unwrap_or("–".into()), R::new(x, r.y + 99.0, w, 22.0), 14.5, 600, Al::G, bl(0.95));
    }
}

// ---- applis cachées ----
pub fn taille_cachees() -> (f32, f32) {
    let n = zone_cachee::liste().len();
    if n == 0 { return (230.0, 52.0); }
    let c = colonnes(n);
    ((c as f32 * 40.0 + 20.0).max(170.0), n.div_ceil(c) as f32 * 40.0 + 38.0)
}
pub unsafe fn cachees(toile: &mut Toile<'_, Action>, cx: &Contexte, r: R) {
    let l = zone_cachee::liste();
    if l.is_empty() { toile.g.txt("Aucune appli cachée", r, 12.5, 500, Al::C, bl(0.6)); return; }
    let n = colonnes(l.len());
    let ech = toile.ech;
    let px = (20.0 * ech).round() as i32;
    let mut dit = String::new();
    for (i, ic) in l.iter().enumerate() {
        let c = R::new(r.cx() - n as f32 * 20.0 + (i % n) as f32 * 40.0, r.y + 10.0 + (i / n) as f32 * 40.0, 40.0, 40.0);
        let s = toile.vise(c);
        if s { toile.g.rr(c.inset(2.0), 10.0, bl(0.13)); dit = ic.nom.lines().next().unwrap_or("").to_string(); }
        // logo du programme, net à la taille exacte ; l'image envoyée par l'appli (souvent 16 px) seulement
        // quand elle porte une information (plusieurs icônes pour une appli) ou qu'il n'y a pas mieux
        let seule = l.iter().filter(|x| x.pid == ic.pid).count() == 1;
        let logo = if seule && !ic.exe.is_empty() {
            let f = Fen { h: 0, titre: String::new(), exe: ic.exe.clone(), aumid: String::new(), ecran: 0 };
            let a = Appli { cle: format!("zone:{}", ic.exe.to_lowercase()), nom: ic.nom.clone(), epingle: None, fens: vec![f] };
            cx.icones.prend(&a, px).map(|x| (a.cle, x))
        } else { None };
        let nb = cx.cfg.icones_noir_et_blanc && !s;
        let alpha = if nb { 0.85 } else { 1.0 };
        // calé sur les pixels réels de l'écran, sans quoi l'image devient floue
        let cadre = |t: f32| R::new(((c.cx() - t / 2.0) * ech).round() / ech, ((c.cy() - t / 2.0) * ech).round() / ech, t, t);
        let image = |x: &Paire| if nb { x.1.clone() } else { x.0.clone() };
        if let Some((cle, x)) = logo { toile.g.image(cle_image(&cle, px as u32, !nb), &image(&x), cadre(px as f32 / ech), alpha); }
        else if let Some((k, x)) = &ic.img {
            toile.g.image(cle_image(&format!("zone{k}"), 0, !nb), &image(x), cadre((x.0.w as f32 / ech).clamp(16.0, 20.0)), alpha);
        }
        else { toile.g.txt(&ic.nom.chars().next().unwrap_or('?').to_uppercase().to_string(), c, 14.0, 600, Al::C, bl(0.85)); }
        toile.pose(c, Action::Cachee(ic.hwnd, ic.id));
    }
    toile.g.txt(&dit, R::new(r.x + 10.0, r.bottom() - 26.0, r.w - 20.0, 20.0), 11.0, 500, Al::C, bl(0.65));
}

// ---- presse-papiers ----
/// Lignes visibles, et hauteur de chacune.
const COPIES: usize = 7;
const COPIE: f32 = 56.0;
pub fn taille_presse() -> (f32, f32) { let n = presse::nombre(); (360.0, if n == 0 { 96.0 } else { 56.0 + n.min(COPIES) as f32 * COPIE }) }
pub unsafe fn presse(toile: &mut Toile<'_, Action>, cx: &Contexte, r: R, defile: &mut usize) {
    let (l, courant) = presse::liste();
    toile.pose(r, Action::Rien);
    toile.g.txt("Presse-papiers", R::new(r.x + 20.0, r.y + 12.0, 200.0, 24.0), 13.0, 600, Al::G, bl(0.95));
    if l.is_empty() { toile.g.txt("Ce que tu copies apparaîtra ici", R::new(r.x, r.y + 42.0, r.w, 36.0), 12.0, 500, Al::C, bl(0.55)); return; }
    toile.bouton(R::new(r.right() - 98.0, r.y + 11.0, 84.0, 26.0), "Tout effacer", &EFFACER, false, Action::EffaceTout);
    *defile = (*defile).min(l.len().saturating_sub(COPIES));
    for (j, i) in l.iter().skip(*defile).take(COPIES).enumerate() {
        copie(toile, cx, R::new(r.x + 8.0, r.y + 46.0 + j as f32 * COPIE, r.w - 16.0, COPIE), i, i.id == courant);
    }
    ascenseur(toile.g, R::new(r.right() - 6.0, r.y + 46.0, 3.0, COPIES as f32 * COPIE), *defile as f32, COPIES as f32, l.len() as f32, 18.0, 0.3);
}
/// `ici` : c'est ce que contient le presse-papiers en ce moment.
unsafe fn copie(toile: &mut Toile<'_, Action>, cx: &Contexte, c: R, i: &Item, ici: bool) {
    let s = toile.vise(c);
    if s { toile.g.rr(c.inset(1.5), 12.0, bl(0.11)); }
    // à gauche : l'image elle-même, l'icône du fichier, ou des lignes de texte
    let q = R::new(c.x + 9.0, c.y + 9.0, 56.0, 38.0);
    toile.g.rr(q, 8.0, bl(0.07));
    match (i.genre, &i.mini) {
        (Genre::Image, Some(m)) => image_dans(toile.g, graine(&format!("presse{}", i.id)), m, q.inset(2.0), 1.0),
        (Genre::Fichiers, _) => {
            let a = Appli {
                cle: cle_fichier(&i.fichier), nom: i.titre.clone(), epingle: Some(Epingle { chemin: i.fichier.clone(), ..Default::default() }),
                fens: vec![]
            };
            toile.icone(cx, &a, R::new(q.cx() - 14.0, q.cy() - 14.0, 28.0, 28.0), s, 1.0);
        }
        _ => for (k, w) in [26.0, 34.0, 18.0].into_iter().enumerate() {
            let y = q.cy() + (k as f32 - 1.0) * 8.0;
            toile.g.trait_((q.cx() - 17.0, y), (q.cx() - 17.0 + w, y), bl(if s { 0.75 } else { 0.45 }), 2.0);
        },
    }
    let l = c.w - 76.0 - if s || ici { 38.0 } else { 14.0 };
    toile.g.txt(&i.titre, R::new(c.x + 76.0, c.y + 9.0, l, 20.0), 12.5, 500, Al::G, bl(if s || ici { 1.0 } else { 0.86 }));
    let d = format!("{} · {}", if ici { "Copié" } else { &i.detail }, depuis(i.quand));
    toile.g.txt(&d, R::new(c.x + 76.0, c.y + 29.0, l, 17.0), 11.0, 500, Al::G, bl(if ici { 0.80 } else { 0.48 }));
    toile.pose(c, Action::Recopie(i.id));
    let (x, y) = (c.right() - 21.0, c.cy());
    if s {
        let b = R::new(x - 14.0, y - 14.0, 28.0, 28.0);
        let sb = toile.vise(b);
        toile.g.rond(x, y, 10.0, bl(if sb { 0.95 } else { 0.12 }));
        croix(toile.g, x, y, 3.4, if sb { gris(0.05, 1.0) } else { bl(0.8) }, 1.5);
        toile.pose(b, Action::Efface(i.id));
    } else if ici { coche_ronde(toile.g, x, y); }
}
