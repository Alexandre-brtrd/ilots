//! Le fond de l'écran de veille : ce qu'il y avait à l'écran, réduit, flouté, assombri, puis agrandi.
use crate::fond::biblio::{vignette, Biblio};
use crate::socle::{config::Repos, formats::wz};
use crate::systeme::{fenetres::Ecran, image::*};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Largeur de travail : assez pour un flou doux, assez peu pour être instantané.
const LARGE: usize = 240;
/// Couleurs en flottants : le flou d'une image 8 bits laisserait des paliers une fois agrandi.
#[derive(Clone)]
pub struct Source { pub w: usize, pub h: usize, px: Vec<[f32; 3]> }
impl Default for Source {
    /// Un dégradé bleu nuit, quand il n'y a rien à lire.
    fn default() -> Source {
        let (w, h) = (LARGE, 135);
        let px = (0..w * h).map(|i| {
            let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
            let t = (1.0 - ((x - 0.7).hypot(y - 0.35) * 1.3)).clamp(0.0, 1.0);
            [0.05 + 0.20 * t, 0.08 + 0.28 * t, 0.16 + 0.44 * t]
        }).collect();
        Source { w, h, px }
    }
}
impl Source {
    fn de(w: usize, h: usize, px: &[u8]) -> Source { Source { w, h, px: px.chunks_exact(4).map(|c| [c[2], c[1], c[0]].map(|v| v as f32 / 255.0)).collect() } }
    /// L'écran tel qu'il est, fenêtres comprises.
    unsafe fn ecran(e: &Ecran) -> Option<Source> {
        let (l, h) = (e.rc.right - e.rc.left, e.rc.bottom - e.rc.top);
        if l <= 0 || h <= 0 { return None; }
        let p = (LARGE as i32 * h / l).max(8);
        let dc = GetDC(None);
        let mut d = Dib::neuve(LARGE as i32, p);
        SetStretchBltMode(d.dc, HALFTONE);
        let ok = StretchBlt(d.dc, 0, 0, LARGE as i32, p, Some(dc), e.rc.left, e.rc.top, l, h, SRCCOPY).as_bool();
        ReleaseDC(None, dc);
        ok.then(|| Source::de(LARGE, p as usize, d.pixels())).filter(|s| !s.px.is_empty())
    }
    /// Le fond d'écran seul : l'image du fond animé, sinon celle de Windows.
    unsafe fn papier(e: &Ecran, anime: bool) -> Option<Source> {
        if anime {
            let b = Biblio::lit();
            let c = b.par_ecran.get(&e.nom).unwrap_or(&b.choix);
            if let Some(i) = b.fond(c).and_then(|f| vignette(&f.chemin)) { return Some(Source::de(i.w as usize, i.h as usize, &i.px)); }
        }
        let mut b = [0u16; 520];
        SystemParametersInfoW(SPI_GETDESKWALLPAPER, b.len() as u32, Some(b.as_mut_ptr() as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)).ok()?;
        let p = (LARGE as i32 * (e.rc.bottom - e.rc.top) / (e.rc.right - e.rc.left).max(1)).max(8) as u32;
        let i = image_fichier(&wz(&b), LARGE as u32, p)?;
        Some(Source::de(i.w as usize, i.h as usize, &i.px))
    }
    pub unsafe fn lit(c: &Repos, e: &Ecran, anime: bool) -> Source {
        match c.fond { 0 => Source::ecran(e), 1 => Source::papier(e, anime).or_else(|| Source::ecran(e)), _ => None }.unwrap_or_default()
    }
    /// Couleur d'ensemble, éclaircie pour rester lisible : celle de l'horloge « assortie ».
    pub fn teinte(&self) -> [f32; 3] {
        let mut s = [0.0f32; 3];
        // les couleurs vives comptent plus que les gris
        for p in &self.px { let v = p[0].max(p[1]).max(p[2]); let q = v - p[0].min(p[1]).min(p[2]) + 0.02; for k in 0..3 { s[k] += p[k] * q; } }
        let m = s[0].max(s[1]).max(s[2]).max(1e-6);
        s.map(|v| 0.42 + 0.58 * v / m)
    }
    pub fn floute(mut self, flou: f32) -> Source {
        let r = (flou.clamp(0.0, 1.0) * 13.0 * self.w as f32 / LARGE as f32).round() as usize;
        // trois passes d'une moyenne glissante valent un flou gaussien
        if r > 0 { for _ in 0..3 { self.px = lisse(&self.px, self.w, self.h, r); self.px = lisse(&self.px, self.h, self.w, r); } }
        self
    }
    /// À la taille voulue, en BGRA opaque. Recadrée sans déformer, assombrie, les bords un peu plus que le centre.
    pub fn rend(&self, w: usize, h: usize, sombre: f32) -> Vec<u8> {
        let mut o = vec![0u8; w * h * 4];
        if o.is_empty() || self.px.is_empty() { return o; }
        let k = (self.w as f32 / w as f32).min(self.h as f32 / h as f32);
        let (dx, dy) = ((self.w as f32 - w as f32 * k) / 2.0, (self.h as f32 - h as f32 * k) / 2.0);
        // sur une page blanche, le texte blanc doit rester lisible même sans assombrir
        let vif = self.px.iter().map(|p| 0.3 * p[0] + 0.59 * p[1] + 0.11 * p[2]).fold(0.0, f32::max);
        let clair = (1.0 - sombre.clamp(0.0, 1.0)).min(0.52 / vif.max(0.01));
        let fils = if o.len() > 1 << 20 { std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).min(6) } else { 1 };
        let part = h.div_ceil(fils);
        let ligne = |y: usize, l: &mut [u8]| {
            let mut g = 0x9E37_79B9u32.wrapping_mul(y as u32 + 1) | 1;
            let v = ((y as f32 + 0.5) * k + dy - 0.5).clamp(0.0, self.h as f32 - 1.0);
            let (y0, fy) = (v as usize, v.fract());
            let y1 = (y0 + 1).min(self.h - 1);
            let qy = (y as f32 / h as f32 - 0.5) * 2.0;
            for (x, p) in l.chunks_exact_mut(4).enumerate() {
                let u = ((x as f32 + 0.5) * k + dx - 0.5).clamp(0.0, self.w as f32 - 1.0);
                let (x0, fx) = (u as usize, u.fract());
                let x1 = (x0 + 1).min(self.w - 1);
                let (a, b, c, d) = (self.px[y0 * self.w + x0], self.px[y0 * self.w + x1], self.px[y1 * self.w + x0], self.px[y1 * self.w + x1]);
                let qx = (x as f32 / w as f32 - 0.5) * 2.0;
                let m = clair * (1.0 - 0.22 * (qx * qx + qy * qy) * 0.5);
                let mut t = [0.0; 3];
                for i in 0..3 { t[i] = (a[i] + (b[i] - a[i]) * fx) * (1.0 - fy) + (c[i] + (d[i] - c[i]) * fx) * fy; }
                // le flou ternit : on rend un peu de couleur
                let gris = 0.3 * t[0] + 0.59 * t[1] + 0.11 * t[2];
                // grain infime, contre les paliers
                g ^= g << 13; g ^= g >> 17; g ^= g << 5;
                let grain = (g & 0xFF) as f32 / 255.0 - 0.5;
                for i in 0..3 { p[2 - i] = ((gris + (t[i] - gris) * 1.22).clamp(0.0, 1.0) * m * 255.0 + 0.5 + grain).clamp(0.0, 255.0) as u8; }
                p[3] = 255;
            }
        };
        std::thread::scope(|s| for (n, b) in o.chunks_mut(part * w * 4).enumerate() {
            let ligne = &ligne;
            s.spawn(move || for (i, l) in b.chunks_exact_mut(w * 4).enumerate() { ligne(n * part + i, l); });
        });
        o
    }
}
/// Moyenne glissante sur les lignes, rendue couchée : deux appels font les deux sens.
fn lisse(px: &[[f32; 3]], w: usize, h: usize, r: usize) -> Vec<[f32; 3]> {
    let mut o = vec![[0.0; 3]; w * h];
    let n = (2 * r + 1) as f32;
    for y in 0..h {
        let l = &px[y * w..(y + 1) * w];
        let a = |i: isize| l[i.clamp(0, w as isize - 1) as usize];
        let mut s = [0.0f32; 3];
        for i in -(r as isize)..=r as isize { for k in 0..3 { s[k] += a(i)[k]; } }
        for x in 0..w {
            o[x * h + y] = s.map(|v| v / n);
            let (e, q) = (a((x + r + 1) as isize), a(x as isize - r as isize));
            for k in 0..3 { s[k] += e[k] - q[k]; }
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn le_flou_garde_la_lumiere() {
        let s = Source { w: 40, h: 20, px: vec![[0.5, 0.25, 1.0]; 800] };
        let f = s.clone().floute(1.0);
        assert!(f.w == 40 && f.h == 20 && f.px.iter().all(|p| (p[0] - 0.5).abs() < 1e-3 && (p[2] - 1.0).abs() < 1e-3));
        assert_eq!(Source::default().rend(64, 36, 1.0).chunks(4).map(|c| c[3] as usize).sum::<usize>(), 64 * 36 * 255);
        assert!(Source::default().rend(64, 36, 1.0).chunks(4).all(|c| c[0] <= 1));
    }
    #[test]
    fn lisse_reste_centre() {
        let mut px = vec![[0.0f32; 3]; 21 * 11];
        px[5 * 21 + 10] = [1.0; 3];
        let o = lisse(&lisse(&px, 21, 11, 2), 11, 21, 2);
        let m = (0..o.len()).max_by(|a, b| o[*a][0].total_cmp(&o[*b][0])).unwrap();
        assert!(o[5 * 21 + 10][0] == o[m][0] && (o.iter().map(|p| p[0]).sum::<f32>() - 1.0).abs() < 1e-3);
    }
}
