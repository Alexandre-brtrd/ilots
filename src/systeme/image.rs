//! Images en mémoire : pixels BGRA prémultipliés, et de quoi les fabriquer.
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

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
/// En-tête d'une image 32 bits, première ligne en haut.
pub fn entete(w: i32, h: i32) -> BITMAPINFO {
    BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() }
}
/// Image en mémoire sur laquelle Windows peut dessiner. Tout est rendu quand elle disparaît.
pub struct Dib { pub dc: HDC, bmp: HBITMAP, vieux: HGDIOBJ, p: *mut u8, pub w: i32, pub h: i32 }
impl Dib {
    pub unsafe fn neuve(w: i32, h: i32) -> Dib {
        let dc = CreateCompatibleDC(None);
        let mut p = std::ptr::null_mut();
        let bmp = CreateDIBSection(Some(dc), &entete(w, h), DIB_RGB_COLORS, &mut p, None, 0).unwrap_or_default();
        Dib { dc, bmp, vieux: SelectObject(dc, bmp.into()), p: p as *mut u8, w, h }
    }
    /// Vide si Windows n'a pas pu créer l'image.
    pub fn pixels(&mut self) -> &mut [u8] {
        if self.p.is_null() { return &mut []; }
        unsafe { let _ = GdiFlush(); std::slice::from_raw_parts_mut(self.p, (self.w * self.h * 4) as usize) }
    }
}
impl Drop for Dib {
    fn drop(&mut self) { unsafe { SelectObject(self.dc, self.vieux); let _ = DeleteObject(self.bmp.into()); let _ = DeleteDC(self.dc); } }
}
/// `corrige` : la source ne sait pas toujours remplir la transparence, et ne prémultiplie pas toujours ses couleurs.
pub unsafe fn hbitmap_img(b: HBITMAP, corrige: bool) -> Option<Img> {
    let mut m = BITMAP::default();
    GetObjectW(b.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut m as *mut _ as _));
    let (w, h) = (m.bmWidth, m.bmHeight.abs());
    if w <= 0 || h <= 0 || w > 1024 || h > 1024 { return None; }
    let mut px = vec![0u8; (w * h * 4) as usize];
    let dc = CreateCompatibleDC(None);
    let n = GetDIBits(dc, b, 0, h as u32, Some(px.as_mut_ptr() as _), &mut entete(w, h), DIB_RGB_COLORS);
    let _ = DeleteDC(dc);
    if n == 0 { return None; }
    if corrige {
        if px.chunks_exact(4).all(|c| c[3] == 0) { for c in px.chunks_exact_mut(4) { c[3] = 255; } }
        if px.chunks_exact(4).any(|c| c[0].max(c[1]).max(c[2]) > c[3]) {
            for c in px.chunks_exact_mut(4) { let a = c[3] as u32; for k in 0..3 { c[k] = (c[k] as u32 * a / 255) as u8; } }
        }
    }
    Some(Img { w: w as u32, h: h as u32, px })
}
pub unsafe fn hicon_img(ic: HICON, t: i32) -> Option<Img> {
    if ic.is_invalid() { return None; }
    // dessinée sur noir puis sur blanc : la différence donne la transparence, même pour les vieilles icônes à masque
    let mut d = Dib::neuve(t, t);
    let mut sur = |fond: u8| { d.pixels().fill(fond); let _ = DrawIconEx(d.dc, 0, 0, ic, t, t, 0, None, DI_NORMAL); d.pixels().to_vec() };
    let (noir, blanc) = (sur(0), sur(255));
    if noir.is_empty() { return None; }
    let mut px = vec![0u8; noir.len()];
    for ((c, n), b) in px.chunks_exact_mut(4).zip(noir.chunks_exact(4)).zip(blanc.chunks_exact(4)) {
        let a = 255 - (0..3).map(|k| (b[k] as i32 - n[k] as i32).clamp(0, 255)).min().unwrap();
        for k in 0..3 { c[k] = (n[k] as i32).min(a) as u8; }
        c[3] = a as u8;
    }
    Some(Img { w: t as u32, h: t as u32, px })
}
/// Image quelconque ramenée à un carré de `t` pixels. `rond` : rayon des coins, en part du côté.
pub unsafe fn decode(f: &windows::Storage::Streams::IRandomAccessStream, t: u32, rond: f32) -> Option<Img> {
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::*;
    let flux: IStream = windows::Win32::System::WinRT::CreateStreamOverRandomAccessStream(f).ok()?;
    let w: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
    let d = w.CreateDecoderFromStream(&flux, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?.GetFrame(0).ok()?;
    let i = recadre(&w, &d, t, t)?;
    Some(if rond > 0.0 { arrondie(i, t as f32 * rond) } else { i })
}
/// Fichier image, recadré au milieu.
pub unsafe fn image_fichier(f: &str, t: u32, u: u32) -> Option<Img> {
    use windows::Win32::{Foundation::GENERIC_READ, System::Com::*};
    if f.is_empty() { return None; }
    let w: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
    let d = w.CreateDecoderFromFilename(&HSTRING::from(f), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).ok()?;
    recadre(&w, &d.GetFrame(0).ok()?, t, u)
}
/// Le milieu de l'image, au format demandé.
pub unsafe fn recadre(w: &IWICImagingFactory, d: &IWICBitmapFrameDecode, t: u32, u: u32) -> Option<Img> {
    let (mut l, mut h) = (0, 0);
    d.GetSize(&mut l, &mut h).ok()?;
    if l == 0 || h == 0 { return None; }
    let (cw, ch) = if l * u > h * t { ((h * t / u).max(1), h) } else { (l, (l * u / t).max(1)) };
    let c = w.CreateBitmapClipper().ok()?;
    c.Initialize(d, &WICRect { X: ((l - cw) / 2) as i32, Y: ((h - ch) / 2) as i32, Width: cw as i32, Height: ch as i32 }).ok()?;
    let e = w.CreateBitmapScaler().ok()?;
    e.Initialize(&c, t, u, WICBitmapInterpolationModeFant).ok()?;
    let v = w.CreateFormatConverter().ok()?;
    v.Initialize(&e, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).ok()?;
    let mut px = vec![0u8; (t * u * 4) as usize];
    v.CopyPixels(std::ptr::null(), t * 4, &mut px).ok()?;
    Some(Img { w: t, h: u, px })
}
/// Réduite si elle dépasse `max` de côté.
pub unsafe fn pixels_wic(w: &IWICImagingFactory, s: &IWICBitmapSource, max: u32) -> Result<(u32, u32, Vec<u8>)> {
    let (mut l, mut h) = (0, 0);
    s.GetSize(&mut l, &mut h)?;
    let mut src = s.clone();
    if l.max(h) > max {
        let k = max as f32 / l.max(h) as f32;
        (l, h) = (((l as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1));
        let e = w.CreateBitmapScaler()?;
        e.Initialize(&src, l, h, WICBitmapInterpolationModeFant)?;
        src = e.cast()?;
    }
    let c = w.CreateFormatConverter()?;
    c.Initialize(&src, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
    let mut px = vec![0u8; (l * h * 4) as usize];
    c.CopyPixels(std::ptr::null(), l * 4, &mut px)?;
    Ok((l, h, px))
}
/// Coins arrondis de `ray` pixels.
pub fn arrondie(mut i: Img, ray: f32) -> Img {
    let (w, h) = (i.w as f32, i.h as f32);
    for (n, p) in i.px.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((n as u32 % i.w) as f32 + 0.5, (n as u32 / i.w) as f32 + 0.5);
        let b = |a: f32, l: f32| (ray - a).max(a - (l - ray)).max(0.0);
        let k = (ray + 0.5 - b(x, w).hypot(b(y, h))).clamp(0.0, 1.0);
        if k < 1.0 { for q in p { *q = (*q as f32 * k) as u8; } }
    }
    i
}
