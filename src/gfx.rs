//! Rendu : Direct2D logiciel vers une image en mémoire, posée à l'écran avec UpdateLayeredWindow.
use std::collections::HashMap;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct R { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
impl R {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> R { R { x, y, w, h } }
    pub fn has(&self, px: f32, py: f32) -> bool { px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h }
    pub fn inset(&self, d: f32) -> R { R::new(self.x + d, self.y + d, self.w - 2.0 * d, self.h - 2.0 * d) }
    pub fn right(&self) -> f32 { self.x + self.w }
    pub fn bottom(&self) -> f32 { self.y + self.h }
    pub fn cx(&self) -> f32 { self.x + self.w / 2.0 }
    pub fn cy(&self) -> f32 { self.y + self.h / 2.0 }
    fn d(&self) -> D2D_RECT_F { D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h } }
}
#[derive(Clone, Copy, PartialEq)]
pub enum Al { G, C, D }

/// Blanc plus ou moins opaque : toute la palette de la barre.
pub fn bl(a: f32) -> D2D1_COLOR_F { D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a } }
pub fn gris(v: f32, a: f32) -> D2D1_COLOR_F { D2D1_COLOR_F { r: v, g: v, b: v, a } }
fn v(x: f32, y: f32) -> Vector2 { Vector2 { X: x, Y: y } }

/// Image BGRA prémultipliée.
#[derive(Clone)]
pub struct Img { pub w: u32, pub h: u32, pub px: Vec<u8> }
impl Img {
    /// Version noir et blanc, éclaircie pour rester lisible sur le verre sombre.
    pub fn nb(&self) -> Img {
        let mut px = self.px.clone();
        let lum = |c: &[u8]| -> f32 {
            let a = c[3] as f32;
            if a < 1.0 { return 0.0; }
            (0.114 * c[0] as f32 + 0.587 * c[1] as f32 + 0.299 * c[2] as f32) / a
        };
        let (mut max, mut som, mut poids) = (0.05f32, 0.0, 0.0);
        for c in self.px.chunks_exact(4) {
            if c[3] > 128 { let l = lum(c); max = max.max(l); som += l; poids += 1.0; }
        }
        let sombre = poids > 0.0 && som / poids < 0.22 && max < 0.5;
        for c in px.chunks_exact_mut(4) {
            let a = c[3] as f32;
            if a < 1.0 { continue; }
            let l = (lum(c) / max).clamp(0.0, 1.0);
            let l = if sombre { 0.92 - 0.35 * l } else { 0.16 + 0.80 * l.powf(0.85) };
            let g = (l * a).clamp(0.0, a) as u8;
            c[0] = g; c[1] = g; c[2] = g;
        }
        Img { w: self.w, h: self.h, px }
    }
    /// Recolore un logo gris : les clairs prennent un dégradé en diagonale, les sombres la couleur du fond.
    pub fn teinte(&self, c: &[[f32; 3]; 3]) -> Img {
        let mut px = self.nb().px;
        for (n, p) in px.chunks_exact_mut(4).enumerate() {
            let a = p[3] as f32;
            if a < 1.0 { continue; }
            // la version noir et blanc va de 0,16 à 0,96
            // contraste renforcé : les anneaux restent nets en petit
            let l = ((p[0] as f32 / a - 0.30) / 0.45).clamp(0.0, 1.0);
            let d = ((n as u32 % self.w) as f32 / self.w as f32 + (n as u32 / self.w) as f32 / self.h as f32) / 2.0;
            for i in 0..3 {
                let clair = c[0][i] + (c[1][i] - c[0][i]) * d;
                p[2 - i] = ((c[2][i] + (clair - c[2][i]) * l) * a / 255.0) as u8;
            }
        }
        Img { w: self.w, h: self.h, px }
    }
}

pub struct Surface {
    pub hwnd: HWND, pub dc: HDC, bmp: HBITMAP, vieux: HGDIOBJ,
    pub px: *mut u8, pub w: i32, pub h: i32,
}
impl Surface {
    pub unsafe fn new(hwnd: HWND, w: i32, h: i32) -> Surface {
        let dc = CreateCompatibleDC(None);
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut p = std::ptr::null_mut();
        let bmp = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut p, None, 0).unwrap_or_default();
        let vieux = SelectObject(dc, bmp.into());
        Surface { hwnd, dc, bmp, vieux, px: p as *mut u8, w, h }
    }
    pub fn pixels(&mut self) -> &mut [u8] {
        if self.px.is_null() { return &mut []; }
        unsafe { std::slice::from_raw_parts_mut(self.px, (self.w * self.h * 4) as usize) }
    }
    /// Comme `montre`, mais n'envoie à Windows que les `haut` premières lignes.
    pub unsafe fn montre_haut(&self, x: i32, y: i32, haut: i32) {
        let bf = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let (p, t, o, r) = (POINT { x, y }, SIZE { cx: self.w, cy: self.h }, POINT { x: 0, y: 0 }, RECT { left: 0, top: 0, right: self.w, bottom: haut.clamp(1, self.h.max(1)) });
        let i = UPDATELAYEREDWINDOWINFO { cbSize: std::mem::size_of::<UPDATELAYEREDWINDOWINFO>() as u32, pptDst: &p, psize: &t, hdcSrc: self.dc, pptSrc: &o, pblend: &bf, dwFlags: ULW_ALPHA, prcDirty: &r, ..Default::default() };
        if !UpdateLayeredWindowIndirect(self.hwnd, &i).as_bool() { self.montre(x, y, 255); }
    }
    pub unsafe fn montre(&self, x: i32, y: i32, alpha: u8) {
        let bf = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: alpha, AlphaFormat: AC_SRC_ALPHA as u8 };
        let _ = UpdateLayeredWindow(self.hwnd, None, Some(&POINT { x, y }), Some(&SIZE { cx: self.w, cy: self.h }),
            Some(self.dc), Some(&POINT { x: 0, y: 0 }), COLORREF(0), Some(&bf), ULW_ALPHA);
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe { SelectObject(self.dc, self.vieux); let _ = DeleteObject(self.bmp.into()); let _ = DeleteDC(self.dc); }
    }
}

pub struct Gfx {
    f: ID2D1Factory, trait_rond: Option<ID2D1StrokeStyle>, dw: IDWriteFactory, rt: ID2D1DCRenderTarget, br: ID2D1SolidColorBrush,
    chiffres: Option<IDWriteTypography>, formats: HashMap<(u32, i32, u8, bool), IDWriteTextFormat>,
    bmps: HashMap<u64, ID2D1Bitmap>, police: String, pub generation: u32,
    /// Opacité appliquée à tout ce qu'on dessine
    pub fondu: f32,
    ech: f32, verres: Vec<(R, f32, f32)>, plaques: HashMap<(i32, i32, i32, i32), Vec<u8>>,
}
impl Gfx {
    pub unsafe fn new(police: &str) -> Result<Gfx> {
        let f: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let (rt, br) = Self::cible(&f)?;
        let trait_rond = f.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 1.0, dashStyle: D2D1_DASH_STYLE_SOLID, dashOffset: 0.0 }, None).ok();
        Ok(Gfx { f, trait_rond, dw, rt, br, formats: HashMap::new(), chiffres: None, bmps: HashMap::new(), police: police.into(), generation: 0, fondu: 1.0, ech: 1.0, verres: vec![], plaques: HashMap::new() })
    }
    unsafe fn cible(f: &ID2D1Factory) -> Result<(ID2D1DCRenderTarget, ID2D1SolidColorBrush)> {
        let mut p = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0, dpiY: 96.0, ..Default::default()
        };
        let rt = match f.CreateDCRenderTarget(&p) {
            Ok(r) => r,
            Err(_) => { p.r#type = D2D1_RENDER_TARGET_TYPE_DEFAULT; f.CreateDCRenderTarget(&p)? }
        };
        rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        let br = rt.CreateSolidColorBrush(&bl(1.0), None)?;
        Ok((rt, br))
    }
    pub unsafe fn debut(&mut self, s: &Surface, echelle: f32) { self.debut_haut(s, echelle, s.h); }
    /// Ne dessine que les `haut` premières lignes ; le reste de la surface garde son contenu.
    pub unsafe fn debut_haut(&mut self, s: &Surface, echelle: f32, haut: i32) {
        self.ech = echelle;
        self.verres.clear();
        let _ = self.rt.BindDC(s.dc, &RECT { left: 0, top: 0, right: s.w, bottom: haut.clamp(1, s.h.max(1)) });
        self.rt.BeginDraw();
        self.rt.Clear(Some(&gris(0.0, 0.0)));
        self.rt.SetTransform(&Matrix3x2 { M11: echelle, M12: 0.0, M21: 0.0, M22: echelle, M31: 0.0, M32: 0.0 });
    }
    pub unsafe fn fin(&mut self, s: &mut Surface) {
        if self.rt.EndDraw(None, None).is_err() {
            if let Ok((rt, br)) = Self::cible(&self.f) { self.rt = rt; self.br = br; self.bmps.clear(); self.generation += 1; }
        }
        let _ = GdiFlush();
        self.pose_verres(s);
    }
    unsafe fn c(&self, c: D2D1_COLOR_F) -> &ID2D1SolidColorBrush { self.br.SetColor(&D2D1_COLOR_F { a: c.a * self.fondu, ..c }); &self.br }
    pub unsafe fn rogne(&self, r: R) { self.rt.PushAxisAlignedClip(&r.d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE); }
    pub unsafe fn derogne(&self) { self.rt.PopAxisAlignedClip(); }

    pub unsafe fn rr(&self, r: R, ray: f32, c: D2D1_COLOR_F) {
        self.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d(), radiusX: ray, radiusY: ray }, self.c(c));
    }
    pub unsafe fn bord(&self, r: R, ray: f32, c: D2D1_COLOR_F, ep: f32) {
        self.rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d(), radiusX: ray, radiusY: ray }, self.c(c), ep, None);
    }
    pub unsafe fn rond(&self, x: f32, y: f32, ray: f32, c: D2D1_COLOR_F) {
        self.rt.FillEllipse(&D2D1_ELLIPSE { point: v(x, y), radiusX: ray, radiusY: ray }, self.c(c));
    }
    pub unsafe fn cercle(&self, x: f32, y: f32, ray: f32, c: D2D1_COLOR_F, ep: f32) {
        self.rt.DrawEllipse(&D2D1_ELLIPSE { point: v(x, y), radiusX: ray, radiusY: ray }, self.c(c), ep, None);
    }
    pub unsafe fn trait_(&self, a: (f32, f32), b: (f32, f32), c: D2D1_COLOR_F, ep: f32) {
        self.rt.DrawLine(v(a.0, a.1), v(b.0, b.1), self.c(c), ep, None);
        // bouts arrondis
        self.rond(a.0, a.1, ep / 2.0, c);
        self.rond(b.0, b.1, ep / 2.0, c);
    }
    pub unsafe fn poly(&self, pts: &[(f32, f32)], plein: bool, c: D2D1_COLOR_F, ep: f32) {
        if pts.len() < 2 { return; }
        let Ok(g) = self.f.CreatePathGeometry() else { return };
        let Ok(s) = g.Open() else { return };
        s.BeginFigure(v(pts[0].0, pts[0].1), if plein { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
        for p in &pts[1..] { s.AddLine(v(p.0, p.1)); }
        s.EndFigure(if plein { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
        let _ = s.Close();
        if plein { self.rt.FillGeometry(&g, self.c(c), None); } else { self.rt.DrawGeometry(&g, self.c(c), ep, self.trait_rond.as_ref()); }
    }
    /// Arc de cercle, angles en degrés, 0 = droite, sens horaire.
    pub unsafe fn arc(&self, x: f32, y: f32, ray: f32, a0: f32, a1: f32, c: D2D1_COLOR_F, ep: f32) {
        let n = 14.max(((a1 - a0).abs() / 5.0) as i32);
        let pts: Vec<_> = (0..=n).map(|i| {
            let a = (a0 + (a1 - a0) * i as f32 / n as f32).to_radians();
            (x + ray * a.cos(), y + ray * a.sin())
        }).collect();
        self.poly(&pts, false, c, ep);
    }
    /// Le faux verre sombre. Mis en file ici, calculé et glissé sous le dessin dans `fin`.
    pub fn verre(&mut self, r: R, ray: f32, opacite: f32) { self.verres.push((r, ray, opacite)); }
    unsafe fn pose_verres(&mut self, s: &mut Surface) {
        if s.pixels().is_empty() { self.verres.clear(); return; }
        let (sw, sh, e) = (s.w, s.h, self.ech);
        for (r, ray, op) in std::mem::take(&mut self.verres) {
            let (w, h) = ((r.w * e).round() as i32, (r.h * e).round() as i32);
            let m = (BORD * e).ceil() as i32;
            let (x0, y0) = ((r.x * e).round() as i32 - m, (r.y * e).round() as i32 - m);
            let k = (w, h, (ray * e * 8.0) as i32, (op * 255.0) as i32);
            // 16 Mo de plaques au plus : une seule d'Alt+Tab en pèse jusqu'à 10
            if !self.plaques.contains_key(&k) && (self.plaques.len() > 48 || self.plaques.values().map(|p| p.len()).sum::<usize>() > 16 << 20) { self.plaques.clear(); }
            let p = self.plaques.entry(k).or_insert_with(|| plaque(w, h, m, ray * e, op, e));
            let lp = w + 2 * m;
            let px = s.pixels();
            for y in 0..h + 2 * m {
                let py = y0 + y;
                if py < 0 || py >= sh { continue; }
                let (xa, xb) = ((-x0).max(0), lp.min(sw - x0));
                if xb <= xa { continue; }
                let src = &p[((y * lp + xa) * 4) as usize..((y * lp + xb) * 4) as usize];
                let o = ((py * sw + x0 + xa) * 4) as usize;
                for (d, c) in px[o..o + src.len()].chunks_exact_mut(4).zip(src.chunks_exact(4)) {
                    let reste = 255 - d[3] as u32;
                    if reste == 0 || c[3] == 0 { continue; }
                    for i in 0..4 { d[i] = (d[i] as u32 + (c[i] as u32 * reste + 127) / 255).min(255) as u8; }
                }
            }
        }
    }

    unsafe fn format(&mut self, t: f32, poids: i32, al: Al, chiffres: bool) -> Option<IDWriteTextFormat> {
        let k = ((t * 10.0) as u32, poids, al as u8, chiffres);
        if let Some(f) = self.formats.get(&k) { return Some(f.clone()); }
        let f = self.dw.CreateTextFormat(&HSTRING::from(&self.police), None, DWRITE_FONT_WEIGHT(poids), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, t, w!("fr-FR")).ok()?;
        let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
        let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
        let _ = f.SetTextAlignment(match al { Al::G => DWRITE_TEXT_ALIGNMENT_LEADING, Al::C => DWRITE_TEXT_ALIGNMENT_CENTER, Al::D => DWRITE_TEXT_ALIGNMENT_TRAILING });
        if let Ok(e) = self.dw.CreateEllipsisTrimmingSign(&f) {
            let _ = f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &e);
        }
        self.formats.insert(k, f.clone());
        Some(f)
    }
    /// Texte sur une ligne, centré en hauteur, chiffres à largeur fixe.
    pub unsafe fn txt(&mut self, s: &str, r: R, t: f32, poids: i32, al: Al, c: D2D1_COLOR_F) {
        if r.w <= 0.0 { return; }
        let Some(f) = self.format(t, poids, al, true) else { return };
        let u: Vec<u16> = s.encode_utf16().collect();
        let Ok(l) = self.dw.CreateTextLayout(&u, &f, r.w, r.h) else { return };
        if self.chiffres.is_none() { if let Ok(ty) = self.dw.CreateTypography() { let _ = ty.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 }); self.chiffres = Some(ty); } }
        if let Some(ty) = &self.chiffres {
            let _ = l.SetTypography(ty, DWRITE_TEXT_RANGE { startPosition: 0, length: u.len() as u32 });
        }
        self.rt.DrawTextLayout(v(r.x, r.y), &l, self.c(c), D2D1_DRAW_TEXT_OPTIONS_CLIP);
    }
    /// Texte plus large que sa place : il défile en boucle, décalé de `dx`.
    pub unsafe fn txt_defile(&mut self, s: &str, r: R, t: f32, poids: i32, c: D2D1_COLOR_F, dx: f32, tour: f32) {
        self.rt.PushAxisAlignedClip(&r.d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        for k in 0..2 { self.txt(s, R::new(r.x - dx + k as f32 * tour, r.y, tour, r.h), t, poids, Al::G, c); }
        self.rt.PopAxisAlignedClip();
    }
    pub unsafe fn largeur(&mut self, s: &str, t: f32, poids: i32) -> f32 {
        let Some(f) = self.format(t, poids, Al::G, true) else { return 0.0 };
        let u: Vec<u16> = s.encode_utf16().collect();
        let Ok(l) = self.dw.CreateTextLayout(&u, &f, 4000.0, 100.0) else { return 0.0 };
        let mut m = DWRITE_TEXT_METRICS::default();
        let _ = l.GetMetrics(&mut m);
        m.widthIncludingTrailingWhitespace
    }
    /// Oublie les très grandes plaques : elles ne servent qu'à Alt+Tab.
    pub fn allege(&mut self) { self.plaques.retain(|_, p| p.len() <= 4 << 20); }
    /// Comme `image`, mais l'image n'est fabriquée que si elle n'est pas déjà en cache.
    pub unsafe fn image_ou(&mut self, cle: u64, f: impl FnOnce() -> Img, r: R, alpha: f32) {
        if self.bmps.contains_key(&cle) { self.image(cle, &Img { w: 1, h: 1, px: vec![0; 4] }, r, alpha); } else { let i = f(); self.image(cle, &i, r, alpha); }
    }
    /// `cle` identifie l'image dans le cache.
    pub unsafe fn image(&mut self, cle: u64, img: &Img, r: R, alpha: f32) {
        if img.w == 0 || alpha <= 0.0 { return; }
        if self.bmps.len() > 400 { self.bmps.clear(); }
        if !self.bmps.contains_key(&cle) {
            let p = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0 };
            if let Ok(b) = self.rt.CreateBitmap(D2D_SIZE_U { width: img.w, height: img.h }, Some(img.px.as_ptr() as _), img.w * 4, &p) { self.bmps.insert(cle, b); }
        }
        if let Some(b) = self.bmps.get(&cle) {
            self.rt.DrawBitmap(b, Some(&r.d()), alpha * self.fondu, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
        }
    }
}

/// Largeur de l'ombre autour d'un îlot.
const BORD: f32 = 8.0;
/// Distance signée au bord d'un rectangle arrondi, et direction vers l'extérieur.
fn sdf(x: f32, y: f32, w: f32, h: f32, r: f32) -> (f32, f32, f32) {
    let (dx, dy) = (x - w / 2.0, y - h / 2.0);
    let (qx, qy) = (dx.abs() - w / 2.0 + r, dy.abs() - h / 2.0 + r);
    let (mx, my) = (qx.max(0.0), qy.max(0.0));
    let l = mx.hypot(my);
    let d = l + qx.max(qy).min(0.0) - r;
    let (nx, ny) = if l > 0.0 { (mx / l, my / l) } else if qx > qy { (1.0, 0.0) } else { (0.0, 1.0) };
    (d, nx * dx.signum(), ny * dy.signum())
}
/// Une plaque de verre sombre avec son ombre, en BGRA prémultiplié.
fn plaque(w: i32, h: i32, m: i32, ray: f32, op: f32, e: f32) -> Vec<u8> {
    let (lw, lh) = (w + 2 * m, h + 2 * m);
    let mut px = vec![0u8; (lw.max(0) * lh.max(0) * 4) as usize];
    if px.is_empty() { return px; }
    let (fw, fh) = (w as f32, h as f32);
    let hr = fh.min(64.0 * e);
    let sur = ray.max(20.0 * e);
    // une grande plaque se partage entre plusieurs cœurs
    let fils = if px.len() > 1 << 20 { std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).min(6) as i32 } else { 1 };
    let part = (lh + fils - 1) / fils;
    let lignes = |y0: i32, px: &mut [u8]| for (n, ligne) in px.chunks_exact_mut((lw * 4) as usize).enumerate() {
        let y = y0 + n as i32;
        let mut g = 0x1234_5678u32 ^ (y as u32).wrapping_mul(0x9E37_79B9) | 1;
        for x in 0..lw {
        let (fx, fy) = ((x - m) as f32 + 0.5, (y - m) as f32 + 0.5);
        // loin des bords, ni ombre ni liseré : le gros de la surface se calcule bien plus vite
        let prof = fx.min(fw - fx).min(fy).min(fh - fy);
        let coeur = prof > sur;
        let (d, nx, ny) = if coeur { (-prof, 0.0, 0.0) } else { sdf(fx, fy, fw, fh, ray) };
        let cov = (0.5 - d).clamp(0.0, 1.0);
        let ds = if cov >= 1.0 { 1.0 } else { sdf(fx, fy - 2.0 * e, fw, fh, ray).0.max(0.0) / (BORD * e * 0.8) };
        let ombre = if ds < 1.0 { 0.30 * (1.0 - ds) * (1.0 - ds) } else { 0.0 };
        let (mut c, mut a) = (0.0f32, 0.0f32);
        if cov > 0.0 {
            let v = fy / fh;
            c = if v < 0.45 { 0.125 - 0.065 * v / 0.45 } else { 0.06 - 0.025 * (v - 0.45) / 0.55 };
            a = op - 0.05 + 0.09 * v;
            c *= a;
            let mut blanc = |q: f32| { let q = q.clamp(0.0, 1.0); c = q + c * (1.0 - q); a = q + a * (1.0 - q); };
            // grande lumière douce en haut à gauche, contre-lumière en bas à droite
            let t1 = 1.0 - ((fx - fw * 0.26) / (fw * 0.55).max(50.0 * e)).hypot((fy + hr * 0.30) / (hr * 1.0));
            if t1 > 0.0 { blanc(0.17 * t1 * t1 * (3.0 - 2.0 * t1)); }
            let t2 = 1.0 - ((fx - fw * 0.84) / (fw * 0.34).max(34.0 * e)).hypot((fy - fh - hr * 0.2) / (hr * 0.62));
            if t2 > 0.0 { blanc(0.11 * t2 * t2); }
            // épaisseur du verre : les bords accrochent la lumière vers l'intérieur
            if !coeur {
            blanc(0.055 * (d / (3.2 * e)).exp());
            // liseré, éclairé d'en haut à gauche
            let l = (-(nx * 0.42 + ny * 0.90)).max(0.0);
            let l2 = (nx * 0.42 + ny * 0.90).max(0.0);
            let cote = 1.0 - 0.55 * (fx / fw);
            let bord = (1.0 - (d + 0.55 * e).abs() / (0.62 * e).max(0.62)).clamp(0.0, 1.0);
            blanc(bord * (0.10 + 0.40 * l.powf(1.4) * cote + 0.15 * l2 * l2 * (1.4 - cote)));
            }
            // grain infime, contre les paliers dans les dégradés
            g ^= g << 13; g ^= g >> 17; g ^= g << 5;
            c += ((g & 0xFF) as f32 / 255.0 - 0.5) / 255.0;
        }
        let (c, a) = (c * cov, a * cov + ombre * (1.0 - cov));
        let i = (x * 4) as usize;
        let a = (a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        let c = ((c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8).min(a);
        ligne[i] = c; ligne[i + 1] = c; ligne[i + 2] = c; ligne[i + 3] = a;
    } };
    if fils <= 1 { lignes(0, &mut px); } else {
        let lignes = &lignes;
        std::thread::scope(|s| for (k, m) in px.chunks_mut((part * lw * 4) as usize).enumerate() { s.spawn(move || lignes(k as i32 * part, m)); });
    }
    px
}
