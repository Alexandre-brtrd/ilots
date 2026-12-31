//! Tout ce qui est tracé à la main : logos, témoins, jauges rondes. Chacun reçoit son centre et sa taille.
use super::gfx::*;
use crate::socle::formats::*;
use crate::systeme::image::Img;
use crate::releves::{media::Morceau, perf::Reseau, rapides, sansfil};
use std::time::Instant;

pub const ROUGE: Couleur = Couleur { r: 1.0, g: 0.27, b: 0.23, a: 1.0 };

// ---- signes simples ----
pub unsafe fn croix(g: &Gfx, x: f32, y: f32, d: f32, c: Couleur, ep: f32) {
    g.trait_((x - d, y - d), (x + d, y + d), c, ep);
    g.trait_((x - d, y + d), (x + d, y - d), c, ep);
}
pub unsafe fn plus(g: &Gfx, x: f32, y: f32, d: f32, c: Couleur, ep: f32) {
    g.trait_((x - d, y), (x + d, y), c, ep);
    g.trait_((x, y - d), (x, y + d), c, ep);
}
/// Chevron : vers la droite, ou vers la gauche si `dx` est négatif.
pub unsafe fn pointe(g: &Gfx, x: f32, y: f32, dx: f32, dy: f32, c: Couleur, ep: f32) {
    g.poly(&[(x - dx, y - dy), (x + dx, y), (x - dx, y + dy)], false, c, ep);
}
/// Coche noire dans un rond blanc : « c'est fait ».
pub unsafe fn coche_ronde(g: &Gfx, x: f32, y: f32) {
    g.rond(x, y, 9.0, bl(0.95));
    g.poly(&[(x - 4.0, y + 0.2), (x - 1.2, y + 3.0), (x + 4.2, y - 3.2)], false, gris(0.05, 1.0), 1.7);
}
/// Petit chevron de fin de ligne.
pub unsafe fn chevron(g: &Gfx, x: f32, y: f32, c: Couleur) {
    let d = 3.4;
    g.poly(&[(x - d * 0.5, y - d), (x + d * 0.6, y), (x - d * 0.5, y + d)], false, c, 1.5);
}
pub unsafe fn loupe(g: &Gfx, x: f32, y: f32, t: f32, s: bool) {
    let c = bl(if s { 1.0 } else { 0.9 });
    g.cercle(x - t * 0.09, y - t * 0.09, t * 0.36, c, t * 0.115);
    g.trait_((x + t * 0.19, y + t * 0.19), (x + t * 0.44, y + t * 0.44), c, t * 0.125);
}
/// Bouton Démarrer.
pub unsafe fn logo(g: &Gfx, x: f32, y: f32, t: f32, s: bool) {
    let (c, e) = (t * 0.46, t * 0.08);
    for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        g.rr(R::new(x - t / 2.0 + i as f32 * (c + e), y - t / 2.0 + j as f32 * (c + e), c, c), t * 0.10, bl(if s { 1.0 } else { 0.92 }));
    }
}
/// Œil ouvert : le mot de passe est visible. Barré : il est caché.
pub unsafe fn oeil(g: &Gfx, x: f32, y: f32, t: f32, c: Couleur, ouvert: bool) {
    // deux arcs d'un même cercle, l'un au-dessus, l'autre au-dessous
    let (r, d) = (t * 0.56, t * 0.30);
    g.arc(x, y + d, r, 212.0, 328.0, c, 1.5);
    g.arc(x, y - d, r, 32.0, 148.0, c, 1.5);
    g.rond(x, y, t * 0.14, c);
    if !ouvert { g.trait_((x - t * 0.36, y + t * 0.36), (x + t * 0.36, y - t * 0.36), c, 1.5); }
}

// ---- mesures ----
/// Cercle de progression, du haut dans le sens des aiguilles. Il s'épaissit à partir de 90 %.
pub unsafe fn anneau(g: &Gfx, x: f32, y: f32, ray: f32, ep: f32, v: Option<f32>) {
    g.cercle(x, y, ray, bl(0.16), ep);
    let p = v.unwrap_or(0.0).clamp(0.0, 100.0);
    let e = if p >= 90.0 { ep * 1.35 } else { ep };
    if p >= 99.9 { g.cercle(x, y, ray, bl(1.0), e); } else if p >= 0.5 { g.arc(x, y, ray, -90.0, -90.0 + 3.6 * p, bl(0.96), e); }
}
/// État du réseau dans la barre. `force` : 0 à 3 arcs.
pub unsafe fn reseau(g: &Gfx, x: f32, y: f32, t: f32, c: Couleur, r: Reseau, force: Option<u8>) {
    let e = t * 0.095;
    if r == Reseau::Cable {
        g.bord(R::new(x - t * 0.45, y - t * 0.40, t * 0.90, t * 0.58), t * 0.10, c, e);
        g.trait_((x, y + t * 0.18), (x, y + t * 0.38), c, e);
        g.trait_((x - t * 0.22, y + t * 0.40), (x + t * 0.22, y + t * 0.40), c, e);
        return;
    }
    let by = y + t * 0.32;
    g.rond(x, by, t * 0.08, c);
    let mut d = c;
    if r == Reseau::Aucun { d.a *= 0.35; }
    // les arcs au-delà de la force reçue restent en retrait
    for (i, k) in [0.27, 0.50, 0.73].into_iter().enumerate() {
        let mut q = d;
        if r == Reseau::Wifi && force.map(|f| i as u8 >= f).unwrap_or(false) { q.a *= 0.28; }
        g.arc(x, by, t * k, -136.0, -44.0, q, e);
    }
    if r == Reseau::Aucun { g.trait_((x - t * 0.38, y - t * 0.38), (x + t * 0.38, y + t * 0.38), c, e); }
}
/// Force du signal : point et trois arcs, éteints au-delà de la force reçue.
pub unsafe fn ondes_wifi(g: &Gfx, x: f32, y: f32, t: f32, c: Couleur, signal: u32) {
    g.rond(x, y - 1.0, 1.7, c);
    for k in 0..3u32 {
        let mut c = c;
        if signal < [20, 45, 70][k as usize] { c.a *= 0.28; }
        g.arc(x, y - 1.0, t * (0.28 + k as f32 * 0.24), 225.0, 315.0, c, 1.8);
    }
}
pub unsafe fn batterie(g: &Gfx, x: f32, y: f32, t: f32, c: Couleur, p: u8, charge: bool) {
    let r = R::new(x - t * 0.5, y - t * 0.27, t * 0.9, t * 0.54);
    g.bord(r, t * 0.14, c, t * 0.075);
    g.rr(R::new(r.right() + t * 0.05, y - t * 0.10, t * 0.075, t * 0.20), t * 0.03, c);
    let i = r.inset(t * 0.11);
    g.rr(R::new(i.x, i.y, (i.w * p as f32 / 100.0).max(t * 0.08), i.h), t * 0.05, c);
    // en charge : un petit repère au-dessus, lisible même batterie pleine
    if charge { let (a, b) = (r.cx(), r.y - t * 0.16); g.poly(&[(a - t * 0.13, b), (a + t * 0.13, b), (a, b - t * 0.17)], true, c, 0.0); }
}
/// `s` : volume, et muet.
pub unsafe fn haut_parleur(g: &Gfx, x: f32, y: f32, t: f32, c: Couleur, s: Option<(f32, bool)>) {
    let x0 = x - t * 0.48;
    g.poly(
        &[
            (x0, y - t * 0.15), (x0 + t * 0.20, y - t * 0.15), (x0 + t * 0.46, y - t * 0.38), (x0 + t * 0.46, y + t * 0.38),
            (x0 + t * 0.20, y + t * 0.15), (x0, y + t * 0.15)
        ],
        true, c, 0.0
    );
    let (v, m) = s.unwrap_or((0.0, true));
    let ox = x0 + t * 0.48;
    if m || v <= 0.0 {
        let (a, d) = (ox + t * 0.32, t * 0.14);
        g.trait_((a - d, y - d), (a + d, y + d), c, t * 0.095);
        g.trait_((a - d, y + d), (a + d, y - d), c, t * 0.095);
        return;
    }
    g.arc(ox, y, t * 0.24, -48.0, 48.0, c, t * 0.095);
    if v > 0.45 { g.arc(ox, y, t * 0.46, -48.0, 48.0, c, t * 0.095); }
}

// ---- son et musique ----
/// Quatre barres fixes : l'icône de la musique.
pub unsafe fn note(g: &Gfx, x: f32, y: f32, t: f32, c: Couleur, joue: bool) {
    let l = if joue { [0.45, 0.95, 0.65, 0.35] } else { [0.18; 4] };
    for (i, h) in l.iter().enumerate() { let px = x + (i as f32 - 1.5) * t * 0.27; g.trait_((px, y - h * t / 2.0), (px, y + h * t / 2.0), c, t * 0.13); }
}
fn barres(g: &Gfx, x: f32, y: f32, a: f32, haut: impl Fn(f32) -> f32) {
    for k in 0..5 { let h = haut(k as f32); unsafe { g.rr(R::new(x + k as f32 * 4.4, y - h / 2.0, 2.6, h), 1.3, bl(a)); } }
}
/// Ondes de l'île : elles bougent avec la musique, sans mesure du son.
pub unsafe fn ondes(g: &Gfx, depuis: Instant, x: f32, y: f32, joue: bool) {
    let t = onde(depuis);
    barres(
        g, x, y, 0.92,
        |q| if joue { 4.0 + 10.0 * (0.5 + 0.5 * (t * (5.1 + q * 1.3) + q * 1.9).sin()) * (0.55 + 0.45 * (t * 2.3 + q).cos().abs()) } else { 3.0 }
    );
}
/// Barres qui suivent le vrai niveau du son ; sans mesure, elles ondulent doucement.
pub unsafe fn egaliseur(g: &Gfx, depuis: Instant, x: f32, y: f32, h: f32, niveau: Option<f32>, joue: bool) {
    let t = onde(depuis);
    barres(g, x, y, if joue { 0.95 } else { 0.45 }, |q| {
        let vague = 0.55 + 0.45 * (t * (6.1 + q * 1.7) + q * 1.9).sin();
        let v = if joue { niveau.map(|n| n.sqrt().min(1.0)).unwrap_or(0.75) * vague } else { 0.0 };
        3.0 + (h - 3.0) * v
    });
}
/// Pochette d'un morceau. Sans image : une croche dans l'île, l'icône de la musique ailleurs.
pub unsafe fn pochette(g: &mut Gfx, m: Option<&Morceau>, r: R, ray: f32, croche: bool) {
    if let Some((k, p)) = m.and_then(|m| m.pochette.as_ref()) { g.image(*k, p, r, 1.0); return; }
    g.rr(r, ray, bl(0.13));
    if !croche { note(g, r.cx(), r.cy(), r.w * 0.45, bl(0.85), m.is_some_and(|m| m.joue)); return; }
    let (x, y, t) = (r.cx(), r.cy(), r.w * 0.5);
    g.rond(x - t * 0.18, y + t * 0.30, t * 0.17, bl(0.85));
    g.trait_((x, y + t * 0.28), (x, y - t * 0.42), bl(0.85), (t * 0.10).max(1.2));
    g.trait_((x, y - t * 0.42), (x + t * 0.30, y - t * 0.24), bl(0.85), (t * 0.12).max(1.2));
}

// ---- appareils et système ----
/// Icône Fluent, numérotée comme dans `icones.a8`.
pub unsafe fn pictogramme(g: &mut Gfx, i: usize, r: R, noir: bool, a: f32) {
    g.image_ou(graine(&format!("picto{i}{noir}")), || rapides::pictogramme(i, noir), r, a);
}
/// Image entière dans un cadre, sans la déformer.
pub unsafe fn image_dans(g: &mut Gfx, cle: u64, i: &Img, cadre: R, a: f32) { g.image(cle, i, cadre.ajuste(i.w as f32, i.h as f32), a); }
pub unsafe fn appareil(g: &Gfx, k: sansfil::Genre, x: f32, y: f32, t: f32, c: Couleur) {
    use sansfil::Genre::*;
    let e = t * 0.10;
    match k {
        Casque => {
            g.arc(x, y + t * 0.02, t * 0.36, 180.0, 360.0, c, e);
            for s in [-1.0, 1.0] { g.rr(R::new(x + s * t * 0.36 - t * 0.10, y + t * 0.02, t * 0.20, t * 0.34), t * 0.08, c); }
        }
        Clavier => {
            g.bord(R::new(x - t * 0.44, y - t * 0.26, t * 0.88, t * 0.52), t * 0.10, c, e);
            for i in 0..4 { g.rond(x + t * (i as f32 - 1.5) * 0.17, y - t * 0.07, t * 0.045, c); }
            g.trait_((x - t * 0.18, y + t * 0.11), (x + t * 0.18, y + t * 0.11), c, e * 0.9);
        }
        Souris => { g.bord(R::new(x - t * 0.24, y - t * 0.40, t * 0.48, t * 0.80), t * 0.24, c, e); g.trait_((x, y - t * 0.22), (x, y - t * 0.08), c, e); }
        Manette => {
            g.rr(R::new(x - t * 0.46, y - t * 0.24, t * 0.92, t * 0.50), t * 0.24, c);
            let mut n = c;
            let v = if c.r > 0.5 { 0.0 } else { 1.0 };
            n.r = v;
            n.g = v;
            n.b = v;
            n.a = 0.85;
            g.trait_((x - t * 0.32, y), (x - t * 0.12, y), n, e * 0.9);
            g.trait_((x - t * 0.22, y - t * 0.10), (x - t * 0.22, y + t * 0.10), n, e * 0.9);
            g.rond(x + t * 0.16, y + t * 0.05, t * 0.055, n);
            g.rond(x + t * 0.30, y - t * 0.05, t * 0.055, n);
        }
        Telephone => {
            g.bord(R::new(x - t * 0.24, y - t * 0.43, t * 0.48, t * 0.86), t * 0.10, c, e);
            g.trait_((x - t * 0.06, y + t * 0.29), (x + t * 0.06, y + t * 0.29), c, e);
        }
        Ordi => {
            g.bord(R::new(x - t * 0.36, y - t * 0.32, t * 0.72, t * 0.48), t * 0.07, c, e);
            g.trait_((x - t * 0.46, y + t * 0.30), (x + t * 0.46, y + t * 0.30), c, e);
        }
        Autre => {
            let (a, b) = (t * 0.20, t * 0.38);
            g.poly(&[(x - a, y - a), (x + a, y + a), (x, y + b), (x, y - b), (x + a, y - a), (x - a, y + a)], false, c, e * 0.9);
        }
    }
}
pub unsafe fn presse_papiers(g: &Gfx, x: f32, y: f32, t: f32, c: Couleur) {
    g.bord(R::new(x - t * 0.36, y - t * 0.38, t * 0.72, t * 0.84), t * 0.13, c, t * 0.095);
    g.rr(R::new(x - t * 0.19, y - t * 0.50, t * 0.38, t * 0.22), t * 0.07, c);
    for (k, l) in [(0.02, 0.18), (0.22, 0.10)] { g.trait_((x - t * 0.18, y + t * k), (x + t * l, y + t * k), c, t * 0.085); }
}
/// Deux curseurs : le panneau de contrôle.
pub unsafe fn curseurs(g: &Gfx, x: f32, y: f32, t: f32, c: Couleur) {
    let (e, a) = (t * 0.095, t * 0.44);
    for (dy, b) in [(-0.21, 0.14), (0.21, -0.14)] {
        let (y, b, q) = (y + t * dy, x + t * b, t * 0.15);
        g.trait_((x - a, y), (b - q, y), c, e);
        g.trait_((b + q, y), (x + a, y), c, e);
        g.arc(b, y, q, 0.0, 359.9, c, e);
    }
}
pub unsafe fn cloche(g: &Gfx, x: f32, y: f32, t: f32, c: Couleur) {
    let e = t * 0.1;
    g.arc(x, y - t * 0.08, t * 0.29, 180.0, 360.0, c, e);
    g.poly(
        &[
            (x - t * 0.29, y - t * 0.08), (x - t * 0.29, y + t * 0.10), (x - t * 0.42, y + t * 0.26), (x + t * 0.42, y + t * 0.26),
            (x + t * 0.29, y + t * 0.10), (x + t * 0.29, y - t * 0.08)
        ],
        false, c, e
    );
    g.arc(x, y + t * 0.32, t * 0.12, 10.0, 170.0, c, e);
}
/// 0 micro, 1 caméra, 2 tasse (rester éveillé), 3 capture d'écran, 4 cadenas, 5 calculatrice.
pub unsafe fn dessine_geste(g: &Gfx, i: usize, x: f32, y: f32, t: f32, c: Couleur) {
    let e = t * 0.095;
    match i {
        0 => {
            g.rr(R::new(x - t * 0.15, y - t * 0.46, t * 0.30, t * 0.54), t * 0.15, c);
            g.arc(x, y - t * 0.08, t * 0.29, 8.0, 172.0, c, e);
            g.trait_((x, y + t * 0.24), (x, y + t * 0.42), c, e);
        }
        1 => {
            g.rr(R::new(x - t * 0.46, y - t * 0.27, t * 0.60, t * 0.54), t * 0.13, c);
            g.poly(&[(x + t * 0.20, y - t * 0.04), (x + t * 0.46, y - t * 0.24), (x + t * 0.46, y + t * 0.24), (x + t * 0.20, y + t * 0.04)], true, c, 0.0);
        }
        2 => {
            g.poly(&[(x - t * 0.36, y - t * 0.12), (x + t * 0.22, y - t * 0.12), (x + t * 0.17, y + t * 0.34), (x - t * 0.31, y + t * 0.34)], true, c, 0.0);
            g.arc(x + t * 0.22, y + t * 0.07, t * 0.15, -80.0, 80.0, c, e);
            for d in [-0.18, 0.05] { g.trait_((x + t * d, y - t * 0.27), (x + t * d, y - t * 0.42), c, e); }
        }
        4 => {
            g.rr(R::new(x - t * 0.32, y - t * 0.06, t * 0.64, t * 0.48), t * 0.10, c);
            g.arc(x, y - t * 0.12, t * 0.20, 180.0, 360.0, c, e);
            for d in [-0.20, 0.20] { g.trait_((x + t * d, y - t * 0.13), (x + t * d, y), c, e); }
        }
        5 => {
            g.bord(R::new(x - t * 0.30, y - t * 0.42, t * 0.60, t * 0.84), t * 0.10, c, e);
            g.rr(R::new(x - t * 0.17, y - t * 0.29, t * 0.34, t * 0.15), t * 0.03, c);
            for i in 0..3 { for j in 0..2 { g.rond(x + t * (i as f32 - 1.0) * 0.145, y + t * (0.04 + j as f32 * 0.18), t * 0.055, c); } }
        }
        _ => {
            let (a, b) = (t * 0.40, t * 0.20);
            for (i, j) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                g.poly(&[(x + i * (a - b), y + j * a), (x + i * a, y + j * a), (x + i * a, y + j * (a - b))], false, c, e);
            }
            g.rond(x, y, t * 0.13, c);
        }
    }
}
/// Temps qu'il fait, dans un carré de côté `t`.
pub unsafe fn ciel(g: &Gfx, code: i64, jour: bool, x: f32, y: f32, t: f32) {
    let c = gris(0.96, 1.0);
    let astre = |x: f32, y: f32, t: f32| {
        if jour {
            g.rond(x, y, t * 0.21, c);
            for k in 0..8 {
                let (s, o) = (k as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                g.trait_((x + o * t * 0.32, y + s * t * 0.32), (x + o * t * 0.43, y + s * t * 0.43), c, t * 0.075);
            }
        } else { g.rond(x, y, t * 0.30, c); g.rond(x + t * 0.15, y - t * 0.11, t * 0.26, gris(0.0, 1.0)); }
    };
    let nuage = |x: f32, y: f32, t: f32, d: f32, c| {
        g.rond(x - t * 0.20, y + t * 0.04, t * 0.17 + d, c);
        g.rond(x + t * 0.03, y - t * 0.09, t * 0.24 + d, c);
        g.rond(x + t * 0.25, y + t * 0.05, t * 0.16 + d, c);
        g.rr(R::new(x - t * 0.37 - d, y + t * 0.01 - d, t * 0.78 + 2.0 * d, t * 0.20 + 2.0 * d), t * 0.10 + d, c);
    };
    match code {
        0 => astre(x, y, t),
        1 | 2 => {
            astre(x + t * 0.17, y - t * 0.15, t * 0.85);
            nuage(x - t * 0.05, y + t * 0.13, t * 0.9, t * 0.06, gris(0.0, 1.0));
            nuage(x - t * 0.05, y + t * 0.13, t * 0.9, 0.0, c);
        }
        45 | 48 => for (k, l) in [0.30, 0.42, 0.36].into_iter().enumerate() {
            let q = y + t * (k as f32 - 1.0) * 0.22;
            g.trait_((x - t * l, q), (x + t * l, q), c, t * 0.09);
        },
        51..=67 | 71..=86 | 95..=99 => {
            nuage(x, y - t * 0.12, t * 0.95, 0.0, c);
            let b = y + t * 0.22;
            if code >= 95 {
                g.poly(
                    &[
                        (x + t * 0.06, b - t * 0.08), (x - t * 0.12, b + t * 0.13), (x, b + t * 0.13), (x - t * 0.05, b + t * 0.30),
                        (x + t * 0.14, b + t * 0.06), (x + t * 0.02, b + t * 0.06)
                    ],
                    true, c, 0.0
                );
            }
            else if (71..=77).contains(&code) || code >= 85 {
                for (i, d) in [(-0.22, 0.0), (0.02, 0.10), (0.25, 0.0)] { g.rond(x + t * i, b + t * (0.05 + d), t * 0.055, c); }
            }
            else {
                for (i, d) in [(-0.20, 0.0), (0.03, 0.06), (0.25, 0.0)] {
                    g.trait_((x + t * i, b + t * d), (x + t * (i - 0.06), b + t * (d + 0.17)), c, t * 0.07);
                }
            }
        }
        _ => nuage(x, y, t, 0.0, c),
    }
}
