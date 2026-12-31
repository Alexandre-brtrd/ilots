//! Ce que fait chaque appli en ce moment, montré dans les aperçus de la barre et d'Alt+Tab.
use super::*;
use crate::socle::formats::*;
use crate::releves::{activites::*, media::{self, Morceau}, notifs::Notif};
use crate::dessin::pictos::*;

#[derive(Clone)]
pub enum Act {
    /// Micro ou caméra utilisés, depuis cette date.
    Appel { micro: bool, camera: bool, depuis: i64 },
    Media(Morceau),
    /// Avancement écrit dans le titre d'une fenêtre, en pour cent.
    Avance(f32, String),
    Tel(Telecharge),
    /// Dernière notification, et leur nombre.
    Notif(Notif, usize),
    Son(Son),
}
pub fn haut(a: &Act) -> f32 { match a { Act::Media(_) => 92.0, Act::Son(_) => 40.0, _ => 48.0 } }
/// Quelque chose bouge en permanence dans cette activité.
pub fn vif(a: &Act) -> bool { match a { Act::Media(m) => m.joue, Act::Son(_) | Act::Appel { .. } | Act::Tel(_) => true, _ => false } }

/// Cette appli joue-t-elle ce morceau ?
fn est_media(cx: &Contexte, a: &Appli, m: &Morceau) -> bool {
    let n = radical(&m.appli).to_lowercase();
    let direct = |a: &Appli| {
        a.epingle.as_ref().is_some_and(|e| !e.aumid.is_empty() && e.aumid.eq_ignore_ascii_case(&m.appli)) || a.nom.to_lowercase() == n
            || a.fens.iter().any(|f| f.aumid.eq_ignore_ascii_case(&m.appli) || (!f.exe.is_empty() && radical(&f.exe).to_lowercase() == n))
    };
    // identifiant inconnu (Firefox, Zen...) : le titre du morceau est dans celui de la fenêtre
    direct(a) || (!cx.applis.toutes().any(direct) && m.titre.chars().count() > 3 && a.fens.iter().any(|f| f.titre.contains(&m.titre)))
}
/// Fenêtre de l'appli qui joue, et identifiant de cette appli.
pub fn fenetre_du_morceau(cx: &Contexte) -> Option<(Option<isize>, String)> {
    let m = cx.releves.media.lock().unwrap().clone()?;
    let f = cx.applis.toutes().find(|a| !a.fens.is_empty() && est_media(cx, a, &m))
        .map(|a| a.fens.iter().find(|f| f.titre.contains(&m.titre)).unwrap_or(&a.fens[0]).h);
    Some((f, m.appli))
}
/// Activités d'une appli, la plus importante d'abord. Avec `f`, seulement ce qui revient à cette fenêtre.
pub fn activites(cx: &Contexte, a: &Appli, f: Option<&Fen>) -> Vec<Act> {
    let mut o = vec![];
    if !cx.cfg.activites { return o; }
    let rang = |h: isize| cx.applis.rang(h);
    // ce qui vaut pour l'appli entière va à sa fenêtre la plus récente
    let chef = f.is_none_or(|f| a.fens.iter().min_by_key(|x| rang(x.h)).is_none_or(|x| x.h == f.h));
    let exe = cle_son(a).unwrap_or_default();
    let e = etat();
    let du_paquet = |p: &str| a.fens.iter().any(|f| f.aumid.split_once('!').is_some_and(|x| x.0.eq_ignore_ascii_case(p)));
    let ici = |l: &[(String, i64)]| l.iter().find(|x| x.0 == exe || du_paquet(&x.0)).map(|x| x.1);
    let (mi, ca) = (ici(&e.micro), ici(&e.camera));
    if chef { if let Some(d) = mi.into_iter().chain(ca).min() { o.push(Act::Appel { micro: mi.is_some(), camera: ca.is_some(), depuis: d }); } }

    let mut medias: Vec<Morceau> = if actif() { media::toutes() } else { vec![] };
    if let Some(m) = cx.releves.media.lock().unwrap().clone() { medias.retain(|x| x.appli != m.appli); medias.insert(0, m); }
    medias.sort_by_key(|m| !m.joue);
    let sien = |m: &Morceau| match f { Some(f) if a.fens.iter().any(|x| x.titre.contains(&m.titre)) => f.titre.contains(&m.titre), _ => chef };
    let m = medias.into_iter().find(|m| est_media(cx, a, m)).filter(sien);
    let media = m.is_some();
    o.extend(m.map(Act::Media));

    let fam = famille(&exe);
    if fam == 0 {
        let vues = a.fens.iter().filter(|x| f.is_none_or(|f| f.h == x.h));
        o.extend(vues.filter_map(|x| avancement_lu(&x.titre, &exe)).next().map(|(v, t)| Act::Avance(v, t)));
    } else if chef {
        // deux navigateurs de la même famille : c'est le dernier utilisé qui télécharge
        let memes = cx.applis.toutes().filter(|x| !x.fens.is_empty() && cle_son(x).is_some_and(|c| famille(&c) == fam));
        let premier = memes.min_by_key(|x| x.fens.iter().map(|f| rang(f.h)).min());
        if premier.is_none_or(|x| x.cle == a.cle) { o.extend(e.tel.iter().find(|t| t.famille == fam).cloned().map(Act::Tel)); }
    }
    let son = e.sons.get(&exe).copied().filter(|s| s.entendu);
    drop(e);
    if chef {
        let n = cx.releves.notifs.lock().unwrap();
        let sienne = |n: &&Notif| {
            let aumid = !n.aumid.is_empty()
                && (a.fens.iter().any(|f| f.aumid.eq_ignore_ascii_case(&n.aumid)) || a.epingle.as_ref().is_some_and(|e| e.aumid.eq_ignore_ascii_case(&n.aumid)));
            epoch() - n.quand < 6 * 3600 && (aumid || (!n.appli.is_empty() && n.appli.eq_ignore_ascii_case(&a.nom)))
        };
        let l: Vec<&Notif> = n.l.iter().filter(sienne).collect();
        o.extend(l.first().map(|x| Act::Notif((*x).clone(), l.len())));
        if f.is_none() || !media { o.extend(son.map(Act::Son)); }
    }
    o
}

fn titre_appel(micro: bool, camera: bool, courts: [&'static str; 3]) -> &'static str {
    if micro && camera { courts[0] } else if micro { courts[1] } else { courts[2] }
}
/// Pictogramme d'une activité, dans un carré de côté `t` centré en `x`, `y`.
unsafe fn signe(g: &mut Gfx, a: &Act, x: f32, y: f32, t: f32) {
    let c = bl(0.96);
    match a {
        Act::Appel { micro, .. } => dessine_geste(g, if *micro { 0 } else { 1 }, x, y, t, c),
        Act::Avance(p, _) => anneau(g, x, y, t * 0.5, t * 0.17, Some(*p)),
        Act::Tel(_) => {
            let (d, e) = (t * 0.42, (t * 0.11).max(1.5));
            g.trait_((x, y - d), (x, y + d * 0.45), c, e);
            g.poly(&[(x - d * 0.62, y - d * 0.1), (x, y + d * 0.5), (x + d * 0.62, y - d * 0.1)], false, c, e);
            g.trait_((x - d * 0.85, y + d), (x + d * 0.85, y + d), c, e);
        }
        Act::Notif(n, _) => match &n.logo {
            Some((k, i)) => { let d = t * 1.25; image_dans(g, *k, i, R::new(x - d / 2.0, y - d / 2.0, d, d), 1.0); }
            None => cloche(g, x, y, t, c)
        },
        Act::Son(s) => haut_parleur(g, x, y, t, c, Some((s.vol, s.muet))),
        Act::Media(_) => {}
    }
}
/// Carte d'une activité dans l'aperçu de la barre.
pub unsafe fn carte(toile: &mut Toile<'_, Action>, cx: &Contexte, r: R, appli: &Appli, a: &Act) {
    toile.g.rr(r, 12.0, bl(0.075));
    let x = r.x + 46.0;
    let deux = |g: &mut Gfx, fin: f32, haut: &str, bas: &str| {
        g.txt(haut, R::new(x, r.y + 7.0, fin - x, 18.0), 12.5, 600, Al::G, bl(0.97));
        g.txt(bas, R::new(x, r.y + 24.0, fin - x, 17.0), 11.0, 500, Al::G, bl(0.60));
    };
    match a {
        Act::Media(m) => carte_media(toile, cx, r, appli, m),
        Act::Appel { micro, camera, depuis } => {
            signe(toile.g, a, r.x + 24.0, r.cy(), 17.0);
            deux(toile.g, r.right() - 74.0, titre_appel(*micro, *camera, ["Appel vidéo", "Micro utilisé", "Caméra utilisée"]), &appli.nom);
            toile.g.rond(r.right() - 16.0, r.cy(), 3.5, ROUGE);
            toile.g.txt(&chrono((epoch() - depuis).max(0) as f64), R::new(r.right() - 84.0, r.y, 60.0, r.h), 13.0, 600, Al::D, bl(0.95));
        }
        Act::Avance(v, t) => {
            signe(toile.g, a, r.x + 24.0, r.cy(), 19.0);
            toile.g.txt(if t.is_empty() { "En cours" } else { t }, R::new(x, r.y + 7.0, r.right() - 60.0 - x, 18.0), 12.5, 600, Al::G, bl(0.97));
            toile.g.txt(&format!("{v:.0} %"), R::new(r.right() - 62.0, r.y + 7.0, 50.0, 18.0), 12.5, 600, Al::D, bl(0.95));
            glissiere(toile.g, R::new(x, r.y + 27.0, r.right() - 12.0 - x, 12.0), v / 100.0, false, true);
        }
        Act::Tel(t) => {
            signe(toile.g, a, r.x + 24.0, r.cy(), 18.0);
            deux(toile.g, r.right() - 12.0, if t.nom.is_empty() { "Téléchargement" } else { &t.nom }, &taille_et_debit(t.octets, t.debit));
        }
        Act::Notif(n, k) => {
            signe(toile.g, a, r.x + 24.0, r.cy(), 18.0);
            deux(toile.g, r.right() - if *k > 1 { 44.0 } else { 12.0 }, &n.titre, if n.texte.is_empty() { &n.appli } else { &n.texte });
            if *k > 1 {
                let c = R::new(r.right() - 38.0, r.cy() - 10.0, 27.0, 20.0);
                toile.g.rr(c, 10.0, bl(0.95));
                toile.g.txt(&(*k).min(99).to_string(), c, 11.5, 700, Al::C, gris(0.05, 1.0));
            }
        }
        Act::Son(s) => {
            let c = R::new(r.x + 6.0, r.y + 4.0, 34.0, 32.0);
            if toile.vise(c) { toile.g.rr(c, 9.0, bl(0.14)); }
            signe(toile.g, a, c.cx(), c.cy(), 16.0);
            let Some(cle) = cle_son(appli) else { return };
            toile.pose(c, Action::MuetDe(cle.clone()));
            let b = R::new(x, r.y + 10.0, r.w - 92.0, 20.0);
            let act = Action::VolumeDe(cle);
            glissiere(toile.g, b, s.vol, !s.muet && (toile.tire(&act) || toile.vise(b)), !s.muet);
            toile.pose(b, act);
            egaliseur(toile.g, cx.releves.depart, r.right() - 32.0, r.cy(), 15.0, Some(s.niveau), !s.muet);
        }
    }
}
unsafe fn carte_media(toile: &mut Toile<'_, Action>, cx: &Contexte, r: R, appli: &Appli, m: &Morceau) {
    pochette(toile.g, Some(m), R::new(r.x + 9.0, r.y + 9.0, 40.0, 40.0), 9.0, false);
    let l = r.w - 99.0;
    toile.g.txt(&m.titre, R::new(r.x + 59.0, r.y + 9.0, l, 21.0), 13.0, 700, Al::G, bl(0.98));
    toile.g.txt(&m.artiste, R::new(r.x + 59.0, r.y + 29.0, l, 18.0), 11.5, 500, Al::G, bl(0.62));
    egaliseur(toile.g, cx.releves.depart, r.right() - 32.0, r.y + 28.0, 16.0, cle_son(appli).and_then(|c| niveau(&c)), m.joue);
    let y = r.y + 70.0;
    for (i, k) in [1u8, 0, 2].into_iter().enumerate() {
        let c = R::new(r.x + 8.0 + i as f32 * 31.0, y - 14.0, 28.0, 28.0);
        let s = toile.vise(c);
        if s { toile.g.rond(c.cx(), c.cy(), 14.0, bl(0.15)); }
        let (x, q, co) = (c.cx(), if k == 1 { -1.0 } else { 1.0 }, bl(if s { 1.0 } else { 0.88 }));
        if k > 0 {
            toile.g.poly(&[(x - q * 5.0, y - 5.0), (x - q * 5.0, y + 5.0), (x + q * 3.6, y)], true, co, 0.0);
            toile.g.trait_((x + q * 5.0, y - 4.2), (x + q * 5.0, y + 4.2), co, 1.6);
        } else if m.joue { for d in [-4.4, 1.2] { toile.g.rr(R::new(x + d, y - 6.0, 3.2, 12.0), 1.0, co); } }
        else { toile.g.poly(&[(x - 4.0, y - 6.5), (x - 4.0, y + 6.5), (x + 7.0, y)], true, co, 0.0); }
        toile.pose(c, Action::Media(m.appli.clone(), k));
    }
    if m.duree <= 0.0 {
        toile.g.txt(if m.joue { "En lecture" } else { "En pause" }, R::new(r.x + 110.0, y - 10.0, r.w - 122.0, 20.0), 11.0, 500, Al::G, bl(0.55));
        return;
    }
    // le curseur se déplace quand c'est le morceau que suit Windows
    let sien = cx.releves.media.lock().unwrap().as_ref().is_some_and(|x| x.appli == m.appli);
    let b = R::new(r.x + 110.0, y - 10.0, r.w - 160.0, 20.0);
    let tire = sien && toile.tire(&Action::Position);
    let v = if tire { part(b, toile.p.0) } else { (m.position() / m.duree) as f32 };
    glissiere(toile.g, b, v, sien && (tire || toile.vise(b)), true);
    if sien { toile.pose(b, Action::Position); }
    toile.g.txt(&format!("-{}", chrono((m.duree * (1.0 - v as f64)).max(0.0))), R::new(b.right() + 2.0, y - 10.0, 37.0, 20.0), 10.5, 500, Al::D, bl(0.6));
}
/// Ligne compacte sous l'aperçu, dans Alt+Tab.
pub unsafe fn bande(g: &mut Gfx, cx: &Contexte, r: R, appli: &Appli, a: &Act) {
    g.rr(r, 9.0, bl(0.10));
    let y = r.cy();
    // texte, place gardée à droite, et barre d'avancement
    let (t, mut fin, mut barre) = match a {
        Act::Media(m) => (
            if m.artiste.is_empty() { m.titre.clone() } else { format!("{} · {}", m.titre, m.artiste) }, 34.0,
            (m.duree > 0.0).then(|| (m.position() / m.duree) as f32)
        ),
        Act::Appel { micro, camera, .. } => (titre_appel(*micro, *camera, ["Appel vidéo", "Micro", "Caméra"]).to_string(), 66.0, None),
        Act::Avance(v, t) => (if t.is_empty() { "En cours".into() } else { t.clone() }, 44.0, Some(v / 100.0)),
        Act::Tel(t) => (taille_et_debit(t.octets, t.debit), 10.0, None),
        Act::Notif(n, _) => (if n.texte.is_empty() || n.titre == n.texte { n.titre.clone() } else { format!("{} : {}", n.titre, n.texte) }, 10.0, None),
        Act::Son(s) => (if s.muet { "Son coupé" } else { "Son en cours" }.to_string(), 34.0, None),
    };
    match a {
        Act::Media(m) => pochette(g, Some(m), R::new(r.x + 3.0, r.y + 3.0, r.h - 6.0, r.h - 6.0), 6.0, false),
        _ => signe(g, a, r.x + r.h / 2.0, y, 14.0)
    }
    let etroite = r.w < 130.0;
    if etroite { fin = 6.0; barre = None; }
    let x = r.x + r.h + 5.0;
    g.txt(&t, R::new(x, r.y, r.right() - fin - x, r.h - if barre.is_some() { 3.0 } else { 0.0 }), 11.5, 600, Al::G, bl(0.94));
    match a {
        _ if etroite => {}
        Act::Media(m) => egaliseur(g, cx.releves.depart, r.right() - 29.0, y - 1.0, 13.0, cle_son(appli).and_then(|c| niveau(&c)), m.joue),
        Act::Son(s) => egaliseur(g, cx.releves.depart, r.right() - 29.0, y, 13.0, Some(s.niveau), !s.muet),
        Act::Appel { depuis, .. } => {
            g.txt(&chrono((epoch() - depuis).max(0) as f64), R::new(r.right() - 74.0, r.y, 54.0, r.h), 11.5, 600, Al::D, bl(0.95));
            g.rond(r.right() - 11.0, y, 3.0, ROUGE);
        }
        Act::Avance(v, _) => g.txt(&format!("{v:.0} %"), R::new(r.right() - 46.0, r.y, 38.0, r.h - 3.0), 11.5, 600, Al::D, bl(0.95)),
        _ => {}
    }
    if let Some(v) = barre { avancement(g, R::new(x, r.bottom() - 5.0, r.right() - 10.0 - x, 2.0), v, 0.18, 0.95); }
}
