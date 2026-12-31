//! Musique en cours, volume général et volume de chaque appli.
use super::*;
use crate::socle::formats::*;
use crate::releves::activites::Son;
use crate::dessin::pictos::*;

/// Hauteur du volume général, puis d'une appli du mélangeur.
const GENERAL: f32 = 60.0;
const LIGNE: f32 = 44.0;
pub fn taille(applis: usize) -> (f32, f32) { (320.0, GENERAL + if applis > 0 { applis as f32 * LIGNE + 14.0 } else { 0.0 }) }

/// Rend vrai si le titre, trop long, doit défiler.
pub unsafe fn musique(toile: &mut Toile<'_, Action>, cx: &Contexte, r: R, entree: Option<Instant>) -> bool {
    let Some(m) = cx.releves.media.lock().unwrap().clone() else { toile.g.txt("Rien en lecture", r, 13.0, 500, Al::C, bl(0.6)); return false };
    toile.pose(R::new(r.x, r.y, r.w, 80.0), Action::Clic(Zone::Musique));
    let rt = R::new(r.x + 22.0, r.y + 16.0, r.w - 44.0, 34.0);
    let lt = toile.g.largeur(&m.titre, 23.0, 700);
    let defile = lt > rt.w;
    if defile {
        // le titre marque une pause de deux secondes puis avance
        let tour = lt + 60.0;
        let c = entree.map(|t| t.elapsed().as_secs_f32()).unwrap_or(0.0) % (2.0 + tour / 32.0);
        toile.g.txt_defile(&m.titre, rt, 23.0, 700, bl(0.98), (c - 2.0).max(0.0) * 32.0, tour);
    } else { toile.g.txt(&m.titre, rt, 23.0, 700, Al::G, bl(0.98)); }
    toile.g.txt(&m.artiste, R::new(r.x + 22.0, r.y + 50.0, r.w - 44.0, 22.0), 13.5, 500, Al::G, bl(0.62));
    let rv = R::new(r.x + 22.0, r.y + 84.0, r.w - 44.0, 22.0);
    let tire = toile.tire(&Action::Position);
    let avance = if tire { part(rv, toile.p.0) } else if m.duree > 0.0 { (m.position() / m.duree) as f32 } else { 0.0 };
    glissiere(toile.g, rv, avance, tire || toile.vise(rv), m.duree > 0.0);
    let y = r.y + 114.0;
    toile.g.txt(&chrono(m.position()), R::new(r.x + 22.0, y, 80.0, 34.0), 12.0, 500, Al::G, bl(0.6));
    if m.duree > 0.0 {
        toile.pose(rv, Action::Position);
        toile.g.txt(&chrono(m.duree), R::new(r.right() - 102.0, y, 80.0, 34.0), 12.0, 500, Al::D, bl(0.6));
    }
    for (i, a) in [Action::Precedent, Action::Pause, Action::Suivant].into_iter().enumerate() {
        let c = R::new(r.cx() - 66.0 + i as f32 * 46.0, y - 3.0, 40.0, 40.0);
        let s = toile.vise(c);
        let (x, y) = (c.cx(), c.cy());
        if i == 1 {
            let n = gris(0.05, 1.0);
            toile.g.rond(x, y, if s { 20.0 } else { 19.0 }, bl(if s { 1.0 } else { 0.94 }));
            if m.joue { for q in [-4.4, 1.0] { toile.g.rr(R::new(x + q, y - 6.5, 3.4, 13.0), 1.0, n); } }
            else { toile.g.poly(&[(x - 4.5, y - 7.0), (x - 4.5, y + 7.0), (x + 7.5, y)], true, n, 0.0); }
        } else {
            if s { toile.g.rond(x, y, 18.0, bl(0.10)); }
            let (q, d, co) = (if i == 0 { -1.0 } else { 1.0 }, 6.0, bl(if s { 1.0 } else { 0.85 }));
            toile.g.poly(&[(x - q * d, y - d), (x - q * d, y + d), (x + q * d * 0.7, y)], true, co, 0.0);
            toile.g.trait_((x + q * d, y - d + 1.0), (x + q * d, y + d - 1.0), co, 1.8);
        }
        toile.pose(c, a);
    }
    defile
}
pub unsafe fn son(toile: &mut Toile<'_, Action>, cx: &Contexte, r: R, mixeur: &[(String, Son)]) {
    if !mixeur.is_empty() {
        toile.pose(r, Action::Rien);
        toile.g.trait_((r.x + 18.0, r.y + GENERAL), (r.right() - 18.0, r.y + GENERAL), bl(0.09), 1.0);
        for (i, (cle, s)) in mixeur.iter().enumerate() { appli(toile, cx, R::new(r.x, r.y + 67.0 + i as f32 * LIGNE, r.w, LIGNE), cle, s); }
    }
    let (v, muet) = cx.releves.son.unwrap_or((0.0, true));
    let c = R::new(r.x + 10.0, r.y + 10.0, 40.0, 40.0);
    haut_parleur(toile.g, c.cx(), c.cy(), 17.0, bl(0.92), cx.releves.son);
    toile.pose(c, Action::Muet);
    let b = R::new(r.x + 58.0, r.y + 19.0, r.w - 122.0, 22.0);
    glissiere(toile.g, b, v, !muet && (toile.vise(b) || toile.tire(&Action::Volume)), !muet);
    toile.g.txt(&format!("{:.0}", v * 100.0), R::new(r.right() - 54.0, r.y, 36.0, GENERAL), 14.0, 600, Al::D, bl(0.95));
    toile.pose(b, Action::Volume);
}
/// Volume d'une appli qui a un son ouvert.
unsafe fn appli(toile: &mut Toile<'_, Action>, cx: &Contexte, r: R, cle: &str, s: &Son) {
    let a = cx.applis.toutes().find(|a| cle_son(a).as_deref() == Some(cle));
    let c = R::new(r.x + 12.0, r.y + 4.0, 36.0, 36.0);
    if toile.vise(c) { toile.g.rr(c, 10.0, bl(0.12)); }
    match a {
        Some(a) => toile.icone(cx, a, R::new(c.cx() - 11.0, c.cy() - 11.0, 22.0, 22.0), !s.muet, if s.muet { 0.4 } else { 1.0 }),
        None => haut_parleur(toile.g, c.cx(), c.cy(), 15.0, bl(0.85), Some((s.vol, s.muet))),
    }
    toile.pose(c, Action::MuetDe(cle.into()));
    let nom = match a {
        Some(a) => a.nom.clone(),
        None => { let mut c = cle.chars(); c.next().map(|x| x.to_uppercase().chain(c).collect()).unwrap_or_default() }
    };
    toile.g.txt(&nom, R::new(r.x + 58.0, r.y + 3.0, r.w - 150.0, 17.0), 11.5, 600, Al::G, bl(if s.muet { 0.5 } else { 0.92 }));
    let t = if s.muet { "muet".to_string() } else { format!("{:.0}", s.vol * 100.0) };
    toile.g.txt(&t, R::new(r.right() - 64.0, r.y + 3.0, 46.0, 17.0), 11.0, 600, Al::D, bl(0.6));
    let b = R::new(r.x + 58.0, r.y + 20.0, r.w - 116.0, 18.0);
    let act = Action::VolumeDe(cle.into());
    glissiere(toile.g, b, s.vol, !s.muet && (toile.vise(b) || toile.tire(&act)), !s.muet);
    toile.pose(b, act);
    egaliseur(toile.g, cx.releves.depart, r.right() - 40.0, r.y + 29.0, 13.0, Some(s.niveau), !s.muet && s.entendu);
}
