//! Ce que montre l'écran de veille. Tout est dessiné dans une page de 900 de haut, agrandie ou réduite ensuite :
//! l'aperçu des réglages et l'écran réel sortent de la même fonction.
use super::*;
use crate::dessin::{controles::*, pictos::*};
use crate::releves::{meteo, notifs::Notif, Contexte};

pub const HAUT: f32 = 900.0;
const MARGE_BORD: f32 = 54.0;
/// Haut de page laissé au minuteur et à la batterie.
const TETE: f32 = 64.0;
/// Cartes : hauteur d'une rangée, et largeur en colonne.
const CARTE: f32 = 240.0;
const COLONNE: f32 = 380.0;
/// Notifications montrées au plus.
const NOTIFS: usize = 4;

/// Ce qui ne vient pas des relevés.
#[derive(Clone, Default)]
pub struct Scene {
    /// Couleur d'ensemble du fond.
    pub teinte: [f32; 3],
    /// Minuteur ou Pomodoro en cours : son nom et le temps restant.
    pub minuteur: Option<(String, String)>,
    /// Écran secondaire : l'heure seule.
    pub seconde: bool,
}
#[derive(Clone, Copy, PartialEq)]
enum Carte { Meteo, Calendrier, Notifs, Musique }

/// Page virtuelle d'un écran : sa largeur, sa hauteur, et l'échelle qui l'y amène.
pub fn page(w: f32, h: f32) -> (f32, f32, f32) { let k = (w / 1200.0).min(h / HAUT).max(0.01); (w / k, h / k, k) }
fn couleur(c: &Repos, s: &Scene, a: f32) -> Couleur {
    let [r, v, b] = match COULEURS[c.couleur as usize % COULEURS.len()].1 { Some(x) => x, None => s.teinte };
    Couleur { r, g: v, b, a }
}

pub unsafe fn dessine(g: &mut Gfx, cx: &Contexte, w: f32, h: f32, s: &Scene) {
    let c = &cx.cfg.repos;
    // tout se décale de quelques points chaque minute : rien ne reste imprimé sur un écran OLED
    let t = heure();
    let m = t.wMinute as f32;
    let (dx, dy) = ((m * 0.9).sin() * 7.0, (m * 0.61).cos() * 6.0);
    if s.seconde { horloge(g, c, s, R::new(dx, dy, w, h), Al::C); return; }
    let l = if c.disposition == 2 { vec![] } else { cartes(cx) };
    let q = R::new(dx, dy, w, h);
    match c.disposition {
        1 => {
            let larg = if l.is_empty() { w - 2.0 * 90.0 } else { w - 3.0 * 90.0 - COLONNE };
            let b = horloge(g, c, s, R::new(q.x + 90.0, q.y, larg, h), Al::G);
            ligne(g, cx, s, R::new(q.x + 94.0, b + 12.0, larg, 34.0), Al::G, !l.contains(&Carte::Meteo));
            colonne(g, cx, &l, R::new(q.x + w - 90.0 - COLONNE, q.y, COLONNE, h));
        }
        _ => {
            let bas = if l.is_empty() { 0.0 } else { CARTE + MARGE_BORD };
            let haut = if bas > 0.0 { TETE } else { 0.0 };
            let b = horloge(g, c, s, R::new(q.x + 60.0, q.y + haut, w - 120.0, h - bas - haut), Al::C);
            ligne(g, cx, s, R::new(q.x, b + 12.0, w, 34.0), Al::C, !l.contains(&Carte::Meteo));
            rangee(g, cx, &l, R::new(q.x, q.y + h - bas, w, CARTE));
        }
    }
    coin(g, cx, s, R::new(q.x, q.y + 34.0, w, 34.0));
}

// ---- horloge ----
/// Date et heure, centrées en hauteur dans `r`. Rend le bas du bloc.
unsafe fn horloge(g: &mut Gfx, c: &Repos, s: &Scene, r: R, al: Al) -> f32 {
    let t = heure();
    let (hh, mm) = (if c.douze { format!("{}", (t.wHour + 11) % 12 + 1) } else { format!("{:02}", t.wHour) }, format!("{:02}", t.wMinute));
    let date = if c.date { 54.0 } else { 0.0 };
    let base = match c.horloge { 2 => 400.0, 3 => 220.0, 4 => 340.0, _ => 220.0 };
    // l'horloge cède toujours devant le reste
    let h = (base * c.taille).min(r.h - date - 100.0).max(40.0);
    let y = r.cy() - (h + date) / 2.0;
    if c.date {
        let d = format!("{} {} {}", JOURS[t.wDayOfWeek as usize % 7], t.wDay, MOIS[(t.wMonth.clamp(1, 12) - 1) as usize]);
        g.txt(&majuscule(&d), R::new(r.x + if al == Al::G { 4.0 } else { 0.0 }, y - 4.0, r.w, 38.0), 27.0, 550, al, couleur(c, s, 0.92));
    }
    let q = R::new(r.x, y + date, r.w, h);
    let sec = c.secondes.then_some(t.wSecond);
    match c.horloge {
        2 => empilee(g, c, s, q, al, &hh, &mm, sec),
        3 => caracteres(g, c, s, q, al, &format!("{hh}:{mm}"), sec),
        4 => cadran(g, c, s, q, al, (t.wHour, t.wMinute), sec),
        n => {
            let poids = if n == 1 { 200 } else { 700 };
            // les chiffres occupent environ 72 % de la taille du texte
            let mut f = h / 0.76;
            let (txt, sx) = (format!("{hh}:{mm}"), sec.map(|s| format!("{s:02}")));
            let larges = |g: &mut Gfx, f: f32| unsafe { (rang(g, &txt, f, poids), sx.as_ref().map(|x| f * 0.07 + rang(g, x, f * 0.30, 500)).unwrap_or(0.0)) };
            let (a, b) = larges(g, f);
            if a + b > r.w { f *= r.w / (a + b); }
            let (lt, ls) = larges(g, f);
            let x = if al == Al::G { q.x - f * 0.04 } else { q.cx() - (lt + ls) / 2.0 };
            ecrit(g, &txt, x, q.cy(), f, poids, couleur(c, s, 0.98));
            if let Some(x2) = sx { ecrit(g, &x2, x + lt + f * 0.07, q.cy() + f * 0.205, f * 0.30, 500, couleur(c, s, 0.6)); }
        }
    }
    q.bottom()
}
/// Place d'un signe : la même pour tous les chiffres, l'heure ne bouge pas quand ils changent.
unsafe fn cases(g: &mut Gfx, t: &str, f: f32, poids: i32) -> Vec<f32> {
    let (n, p) = (g.largeur("0", f, poids) * 0.99, g.largeur(":", f, poids));
    t.chars().map(|c| if c == ':' { p } else { n }).collect()
}
unsafe fn rang(g: &mut Gfx, t: &str, f: f32, poids: i32) -> f32 { cases(g, t, f, poids).iter().sum() }
/// Chiffre par chiffre. `y` : milieu. Les deux-points remontent à mi-hauteur des chiffres.
unsafe fn ecrit(g: &mut Gfx, t: &str, mut x: f32, y: f32, f: f32, poids: i32, co: Couleur) {
    for (c, l) in t.chars().zip(cases(g, t, f, poids)) {
        let leve = if c == ':' { f * 0.085 } else { 0.0 };
        g.txt(&c.to_string(), R::new(x - f, y - f * 0.75 - leve, l + 2.0 * f, f * 1.5), f, poids, Al::C, co);
        x += l;
    }
}
fn majuscule(t: &str) -> String { t.chars().take(1).flat_map(char::to_uppercase).chain(t.chars().skip(1)).collect() }
/// Les heures au-dessus des minutes, serrées.
unsafe fn empilee(g: &mut Gfx, c: &Repos, s: &Scene, q: R, al: Al, hh: &str, mm: &str, sec: Option<u16>) {
    let f = q.h / 2.0 / 0.80;
    let l = rang(g, "00", f, 750);
    let x = if al == Al::G { q.x - f * 0.04 } else { q.cx() - l / 2.0 };
    for (i, (t, a)) in [(hh, 0.98), (mm, 0.55)].into_iter().enumerate() {
        let d = if t.len() == 1 { l / 4.0 } else { 0.0 };
        ecrit(g, t, x + d, q.y + q.h * (0.25 + 0.5 * i as f32), f, 750, couleur(c, s, a));
    }
    if let Some(n) = sec { g.txt(&format!("{n:02}"), R::new(x + l + f * 0.10, q.y + q.h * 0.75, f, f * 0.36), f * 0.24, 500, Al::G, couleur(c, s, 0.6)); }
}
/// Chiffres de 5 sur 7, une ligne par octet.
const CHIFFRES: [[u8; 7]; 11] = [
    [14, 17, 19, 21, 25, 17, 14], [4, 12, 4, 4, 4, 4, 14], [14, 17, 1, 2, 4, 8, 31], [31, 2, 4, 2, 1, 17, 14], [2, 6, 10, 18, 31, 2, 2],
    [31, 16, 30, 1, 1, 17, 14], [6, 8, 16, 30, 17, 17, 14], [31, 1, 2, 4, 8, 8, 8], [14, 17, 17, 14, 17, 17, 14], [14, 17, 17, 15, 1, 2, 12],
    [0, 4, 4, 0, 4, 4, 0],
];
/// L'heure écrite en petits caractères, comme les fonds ASCII. Ils changent à chaque minute, ou chaque seconde.
unsafe fn caracteres(g: &mut Gfx, c: &Repos, s: &Scene, q: R, al: Al, t: &str, sec: Option<u16>) {
    const SIGNES: [&str; 12] = ["0", "1", "#", "x", "5", "$", "=", "+", "*", "7", "8", "3"];
    // deux caractères par point, dans chaque sens ; les deux-points sont plus étroits
    let large = |d: char| if d == ':' { 3 } else { 5 };
    let n: usize = t.chars().map(|d| large(d) + 1).sum::<usize>() - 1;
    let mut p = q.h / 14.0;
    let pas = 0.78;
    if n as f32 * 2.0 * p * pas > q.w { p = q.w / (n as f32 * 2.0 * pas); }
    let (lx, y0) = (p * pas, q.cy() - 7.0 * p);
    let mut x = if al == Al::G { q.x } else { q.cx() - n as f32 * lx };
    let mut g0 = 0x2545_F491u32 ^ (heure().wMinute as u32 * 7919 + sec.unwrap_or(0) as u32 * 104_729 + 1);
    for d in t.chars() {
        let f = &CHIFFRES[d.to_digit(10).unwrap_or(10) as usize];
        let decale = if d == ':' { 1 } else { 0 };
        for j in 0..14 { for i in 0..large(d) * 2 {
            g0 ^= g0 << 13; g0 ^= g0 >> 17; g0 ^= g0 << 5;
            if f[j / 2] >> (4 - (i / 2 + decale)) & 1 == 0 { continue; }
            let a = 0.78 + 0.22 * (g0 >> 8 & 0xFF) as f32 / 255.0;
            g.txt(SIGNES[g0 as usize % 12], R::new(x + i as f32 * lx - p, y0 + j as f32 * p - p * 0.5, lx + 2.0 * p, p * 2.0), p * 1.12, 700, Al::C, couleur(c, s, a));
        } }
        x += (large(d) + 1) as f32 * 2.0 * lx;
    }
}
unsafe fn cadran(g: &mut Gfx, c: &Repos, s: &Scene, q: R, al: Al, (hh, mm): (u16, u16), sec: Option<u16>) {
    let ray = q.h / 2.0;
    let (x, y) = (if al == Al::G { q.x + ray } else { q.cx() }, q.cy());
    g.rond(x, y, ray, gris(0.0, 0.22));
    for k in 0..60 {
        let (si, co) = (k as f32 * std::f32::consts::PI / 30.0).sin_cos();
        let (a, e, o) = if k % 15 == 0 { (0.80, 0.022, 0.95) } else if k % 5 == 0 { (0.85, 0.014, 0.7) } else { (0.91, 0.007, 0.35) };
        g.trait_((x + si * ray * a, y - co * ray * a), (x + si * ray * 0.94, y - co * ray * 0.94), couleur(c, s, o), ray * e);
    }
    let aiguille = |tours: f32, l: f32, e: f32, a: f32| {
        let (si, co) = (tours * std::f32::consts::TAU).sin_cos();
        unsafe { g.trait_((x - si * ray * 0.10, y + co * ray * 0.10), (x + si * ray * l, y - co * ray * l), couleur(c, s, a), ray * e); }
    };
    let mi = mm as f32 + sec.unwrap_or(0) as f32 / 60.0;
    aiguille((hh % 12) as f32 / 12.0 + mi / 720.0, 0.48, 0.052, 0.98);
    aiguille(mi / 60.0, 0.74, 0.034, 0.98);
    if let Some(n) = sec { aiguille(n as f32 / 60.0, 0.82, 0.011, 0.7); }
    g.rond(x, y, ray * 0.045, couleur(c, s, 1.0));
}

// ---- une ligne sous l'heure, et le coin ----
/// Météo et nombre de notifications, quand elles n'ont pas leur carte.
unsafe fn ligne(g: &mut Gfx, cx: &Contexte, s: &Scene, r: R, al: Al, meteo_ici: bool) {
    let c = &cx.cfg.repos;
    let temps = if c.meteo && meteo_ici { cx.releves.meteo.lock().unwrap().temps.clone() } else { None };
    let n = if c.notifs && c.disposition == 2 { cx.releves.notifs.lock().unwrap().l.len() } else { 0 };
    let m = temps.as_ref().map(|t| format!("{}  {}", degres(cx, t.temp), meteo::nom(t.code)));
    let n = (n > 0).then(|| nombre(n));
    let (lm, ln) = (m.as_ref().map(|t| g.largeur(t, 20.0, 550) + 42.0).unwrap_or(0.0), n.as_ref().map(|t| g.largeur(t, 20.0, 550) + 32.0).unwrap_or(0.0));
    let esp = if lm > 0.0 && ln > 0.0 { 34.0 } else { 0.0 };
    let mut x = if al == Al::G { r.x } else { r.cx() - (lm + esp + ln) / 2.0 };
    if let (Some(m), Some(t)) = (m, temps) {
        ciel(g, t.code, t.jour, x + 15.0, r.cy(), 32.0);
        g.txt(&m, R::new(x + 42.0, r.y, lm, r.h), 20.0, 550, Al::G, couleur(c, s, 0.9));
        x += lm + esp;
    }
    if let Some(n) = n {
        cloche(g, x + 11.0, r.cy(), 22.0, couleur(c, s, 0.9));
        g.txt(&n, R::new(x + 32.0, r.y, ln, r.h), 20.0, 550, Al::G, couleur(c, s, 0.9));
    }
}
/// Batterie à droite, minuteur au milieu.
unsafe fn coin(g: &mut Gfx, cx: &Contexte, s: &Scene, r: R) {
    let c = &cx.cfg.repos;
    if let (true, Some(b)) = (c.batterie, cx.releves.batterie) {
        g.txt(&format!("{} %", b.pct), R::new(r.right() - 54.0 - 90.0, r.y, 90.0, r.h), 17.0, 600, Al::D, couleur(c, s, 0.85));
        batterie(g, r.right() - 54.0 - 72.0, r.cy(), 26.0, couleur(c, s, 0.85), b.pct, b.charge);
    }
    if let (true, Some((n, t))) = (c.minuteur, &s.minuteur) {
        let (a, b) = (g.largeur(n, 16.0, 500), g.largeur(t, 18.0, 650));
        let l = a + b + 50.0;
        // à gauche en disposition latérale, pour ne pas flotter seul au milieu
        let q = R::new(if c.disposition == 1 { r.x + 90.0 } else { r.cx() - l / 2.0 }, r.y - 2.0, l, 38.0);
        carte(g, q, 19.0);
        g.txt(n, R::new(q.x + 18.0, q.y, a + 4.0, q.h), 16.0, 500, Al::G, bl(0.75));
        g.txt(t, R::new(q.x + 30.0 + a, q.y, b + 6.0, q.h), 18.0, 650, Al::G, bl(0.98));
    }
}

// ---- cartes ----
unsafe fn carte(g: &Gfx, r: R, ray: f32) { g.rr(r, ray, gris(0.02, 0.34)); g.bord(r.inset(0.5), ray, bl(0.11), 1.0); }
/// Celles qui ont quelque chose à dire : une carte vide ne se montre pas.
fn cartes(cx: &Contexte) -> Vec<Carte> {
    let (c, r) = (&cx.cfg.repos, cx.releves);
    let mut l = vec![];
    if c.meteo && r.meteo.lock().unwrap().temps.is_some() { l.push(Carte::Meteo); }
    if c.calendrier { l.push(Carte::Calendrier); }
    if c.notifs && !r.notifs.lock().unwrap().l.is_empty() { l.push(Carte::Notifs); }
    if c.musique && r.media.lock().unwrap().as_ref().is_some_and(|m| !m.titre.is_empty()) { l.push(Carte::Musique); }
    l
}
/// Sous l'horloge, côte à côte.
unsafe fn rangee(g: &mut Gfx, cx: &Contexte, l: &[Carte], r: R) {
    if l.is_empty() { return; }
    let large = |c: &Carte| match c { Carte::Meteo => 340.0, Carte::Calendrier => 300.0, Carte::Notifs => 380.0, Carte::Musique => 330.0 };
    let tot = l.iter().map(large).sum::<f32>() + 20.0 * (l.len() - 1) as f32;
    // trop larges pour un écran étroit : elles rétrécissent ensemble, posées sur la même ligne
    let k = ((r.w - 2.0 * MARGE_BORD) / tot).min(1.0);
    let avant = g.loupe(r.cx() - tot * k / 2.0, r.y + CARTE * (1.0 - k), k);
    let mut x = 0.0;
    for c in l { une(g, cx, *c, R::new(x, 0.0, large(c), CARTE)); x += large(c) + 20.0; }
    g.rend_vue(avant);
}
/// À droite, l'une sous l'autre.
unsafe fn colonne(g: &mut Gfx, cx: &Contexte, l: &[Carte], r: R) {
    if l.is_empty() { return; }
    let n = groupes(cx).len().min(NOTIFS);
    let haut = |c: &Carte| match c { Carte::Meteo => 210.0, Carte::Calendrier => CARTE, Carte::Notifs => 58.0 + 47.0 * n as f32, Carte::Musique => 112.0 };
    let tot = l.iter().map(haut).sum::<f32>() + 18.0 * (l.len() - 1) as f32;
    let k = ((r.h - 2.0 * 80.0) / tot).min(1.0);
    let avant = g.loupe(r.right() - r.w * k, r.cy() - tot * k / 2.0, k);
    let mut y = 0.0;
    for c in l { une(g, cx, *c, R::new(0.0, y, r.w, haut(c))); y += haut(c) + 18.0; }
    g.rend_vue(avant);
}
unsafe fn une(g: &mut Gfx, cx: &Contexte, c: Carte, r: R) {
    carte(g, r, 24.0);
    match c { Carte::Meteo => meteo_(g, cx, r), Carte::Calendrier => calendrier(g, r), Carte::Notifs => notifs(g, cx, r), Carte::Musique => musique(g, cx, r) }
}
unsafe fn meteo_(g: &mut Gfx, cx: &Contexte, r: R) {
    let (v, t) = { let m = cx.releves.meteo.lock().unwrap(); (m.ville.clone().unwrap_or_default(), m.temps.clone()) };
    let Some(t) = t else { return };
    let (x, w) = (r.x + 22.0, r.w - 44.0);
    let bas = r.bottom();
    // en rangée, la carte est plus haute que son texte : il se place au milieu
    let r = R::new(r.x, r.y + ((r.h - 210.0) * 0.4).max(0.0), r.w, r.h);
    g.txt(&v.nom, R::new(x, r.y + 15.0, w - 60.0, 22.0), 14.5, 600, Al::G, bl(0.7));
    let ici = degres(cx, t.temp);
    g.txt(&ici, R::new(x - 2.0, r.y + 36.0, 150.0, 62.0), 50.0, 600, Al::G, bl(1.0));
    ciel(g, t.code, t.jour, r.right() - 52.0, r.y + 48.0, 58.0);
    let l = g.largeur(&ici, 50.0, 600) + 14.0;
    g.txt(meteo::nom(t.code), R::new(x + l, r.y + 46.0, w - l - 62.0, 22.0), 15.0, 600, Al::G, bl(0.96));
    g.txt(&format!("Ressenti {}", degres(cx, t.ressenti)), R::new(x + l, r.y + 67.0, w - l - 62.0, 20.0), 13.0, 500, Al::G, bl(0.6));
    let y = bas - 98.0;
    g.trait_((x, y), (r.right() - 22.0, y), bl(0.12), 1.0);
    let c = w / 5.0;
    for (k, j) in t.jours.iter().skip(1).take(5).enumerate() {
        let q = R::new(x + k as f32 * c, y + 10.0, c, 16.0);
        let n = jour_semaine(j.date.0, j.date.1, j.date.2);
        g.txt(JOURS_COURTS[n as usize % 7], q, 11.5, 550, Al::C, bl(0.55));
        ciel(g, j.code, true, q.cx(), y + 43.0, 26.0);
        g.txt(&format!("{} {}", degres(cx, j.max), degres(cx, j.min)), R::new(q.x - 4.0, y + 61.0, c + 8.0, 18.0), 12.0, 600, Al::C, bl(0.9));
    }
}
unsafe fn calendrier(g: &mut Gfx, r: R) {
    let t = heure();
    let (a, m) = (t.wYear as i32, t.wMonth as i32);
    g.txt(&majuscule(&format!("{} {a}", MOIS[(m.clamp(1, 12) - 1) as usize])), R::new(r.x + 22.0, r.y + 13.0, r.w - 44.0, 22.0), 14.5, 650, Al::G, bl(0.92));
    let w = (r.w - 32.0) / 7.0;
    for (i, j) in ["l", "m", "m", "j", "v", "s", "d"].iter().enumerate() {
        g.txt(j, R::new(r.x + 16.0 + i as f32 * w, r.y + 40.0, w, 18.0), 11.0, 600, Al::C, bl(0.45));
    }
    let (debut, n) = (jour_semaine(a, m, 1), jours_du_mois(a, m));
    let rangs = (debut + n + 6) / 7;
    let h = (r.h - 62.0 - 12.0) / rangs as f32;
    for j in 1..=n {
        let i = debut + j - 1;
        let c = R::new(r.x + 16.0 + (i % 7) as f32 * w, r.y + 62.0 + (i / 7) as f32 * h, w, h);
        let (auj, passe) = (j == t.wDay as i32, j < t.wDay as i32);
        if auj { g.rond(c.cx(), c.cy(), (h / 2.0 - 0.5).min(15.0), bl(0.97)); }
        let co = if auj { gris(0.04, 1.0) } else { bl(if passe { 0.35 } else if i % 7 >= 5 { 0.6 } else { 0.92 }) };
        g.txt(&j.to_string(), c, 13.0, if auj { 750 } else { 550 }, Al::C, co);
    }
}
/// Une ligne par notification, ou par appli quand leur contenu reste caché.
fn groupes(cx: &Contexte) -> Vec<(Notif, usize)> {
    let l = cx.releves.notifs.lock().unwrap().l.clone();
    if cx.cfg.repos.contenu { return l.into_iter().map(|n| (n, 1)).collect(); }
    let mut v: Vec<(Notif, usize)> = vec![];
    for n in l { match v.iter_mut().find(|x| x.0.appli == n.appli) { Some(x) => x.1 += 1, None => v.push((n, 1)) } }
    v
}
unsafe fn notifs(g: &mut Gfx, cx: &Contexte, r: R) {
    let l = groupes(cx);
    let (x, tot) = (r.x + 22.0, l.iter().map(|x| x.1).sum::<usize>());
    // contenu caché, en rangée : le compte en grand, et les applis en dessous, comme la météo
    if !cx.cfg.repos.contenu && r.h > 200.0 && l.len() < NOTIFS { compte(g, &l, tot, r); return; }
    g.txt("Notifications", R::new(x, r.y + 13.0, 200.0, 22.0), 14.5, 650, Al::G, bl(0.92));
    g.txt(&tot.to_string(), R::new(r.right() - 82.0, r.y + 13.0, 60.0, 22.0), 14.5, 600, Al::D, bl(0.5));
    for (k, (n, nb)) in l.iter().take(NOTIFS).enumerate() {
        let q = R::new(x, r.y + 46.0 + k as f32 * 47.0, r.w - 44.0, 42.0);
        let i = R::new(q.x, q.cy() - 16.0, 32.0, 32.0);
        logo_notif(g, n, i);
        let cachees = nombre(*nb);
        let (haut, bas) = if cx.cfg.repos.contenu { (n.titre.as_str(), if n.texte.is_empty() { &n.appli } else { &n.texte }.as_str()) } else { (n.appli.as_str(), cachees.as_str()) };
        g.txt(haut, R::new(q.x + 44.0, q.y + 1.0, q.w - 44.0 - 74.0, 20.0), 14.0, 600, Al::G, bl(0.97));
        g.txt(bas, R::new(q.x + 44.0, q.y + 21.0, q.w - 44.0, 18.0), 12.5, 500, Al::G, bl(0.62));
        g.txt(&depuis(n.quand), R::new(q.right() - 70.0, q.y + 1.0, 70.0, 20.0), 11.5, 500, Al::D, bl(0.45));
    }
}
fn nombre(n: usize) -> String { format!("{n} notification{}", if n > 1 { "s" } else { "" }) }
unsafe fn logo_notif(g: &mut Gfx, n: &Notif, i: R) {
    match &n.logo {
        Some((k, im)) => g.image(*k, im, i, 1.0),
        None => { g.rond(i.cx(), i.cy(), i.w / 2.0, bl(0.15)); cloche(g, i.cx(), i.cy(), i.w * 0.53, bl(0.9)); }
    }
}
unsafe fn compte(g: &mut Gfx, l: &[(Notif, usize)], tot: usize, r: R) {
    let (x, y) = (r.x + 22.0, r.bottom() - 98.0);
    let t = tot.to_string();
    g.txt(&t, R::new(x - 2.0, r.y + 34.0, 160.0, 70.0), 58.0, 600, Al::G, bl(1.0));
    let d = g.largeur(&t, 58.0, 600) + 14.0;
    g.txt(if tot > 1 { "notifications" } else { "notification" }, R::new(x + d, r.y + 47.0, r.w - 44.0 - d, 22.0), 15.0, 600, Al::G, bl(0.96));
    let dernier = l.iter().map(|x| x.0.quand).max().unwrap_or(0);
    g.txt(&format!("La dernière : {}", depuis(dernier)), R::new(x + d, r.y + 68.0, r.w - 44.0 - d, 20.0), 13.0, 500, Al::G, bl(0.6));
    g.trait_((x, y), (r.right() - 22.0, y), bl(0.12), 1.0);
    let c = (r.w - 44.0) / l.len() as f32;
    for (k, (n, nb)) in l.iter().enumerate() {
        let q = R::new(x + k as f32 * c, y + 31.0, 36.0, 36.0);
        logo_notif(g, n, q);
        g.txt(&n.appli, R::new(q.right() + 11.0, q.y, c - 51.0, 20.0), 13.5, 600, Al::G, bl(0.95));
        g.txt(&nb.to_string(), R::new(q.right() + 11.0, q.y + 19.0, c - 51.0, 17.0), 12.5, 500, Al::G, bl(0.6));
    }
}
unsafe fn musique(g: &mut Gfx, cx: &Contexte, r: R) {
    let Some(m) = cx.releves.media.lock().unwrap().clone() else { return };
    let part = if m.duree > 0.0 { (m.position() / m.duree) as f32 } else { 0.0 };
    // en rangée, la pochette est au-dessus ; en colonne, à côté
    let haute = r.h > 160.0;
    let t = if haute { 112.0 } else { 72.0 };
    let p = R::new(r.x + 20.0, r.y + 20.0, t, t);
    pochette(g, Some(&m), p, 14.0, true);
    let (x, y, w) = if haute { (r.x + 20.0, p.bottom() + 13.0, r.w - 40.0) } else { (p.right() + 16.0, r.y + 22.0, r.w - t - 56.0) };
    g.txt(&m.titre, R::new(x, y, w, 24.0), 17.0, 650, Al::G, bl(0.98));
    g.txt(&m.artiste, R::new(x, y + 24.0, w, 20.0), 13.5, 500, Al::G, bl(0.62));
    let b = R::new(x, if haute { r.bottom() - 26.0 } else { y + 58.0 }, w, 5.0);
    if m.duree > 0.0 { avancement(g, b, part.max(1e-4), 0.18, 0.92); }
    if haute {
        g.txt(if m.joue { "En lecture" } else { "En pause" }, R::new(p.right() + 16.0, p.y, r.w - t - 56.0, 22.0), 13.0, 550, Al::G, bl(0.55));
        if m.duree > 0.0 { g.txt(&format!("{} / {}", chrono(m.position()), chrono(m.duree)), R::new(p.right() + 16.0, p.y + 22.0, r.w - t - 56.0, 22.0), 13.0, 550, Al::G, bl(0.8)); }
    }
}
