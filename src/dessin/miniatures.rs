//! Aperçus en direct, fournis par Windows (DWM) et posés dans une fenêtre à nous.
use super::gfx::R;
use crate::systeme::{fenetres::hw, nos_fenetres::au_dessus};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Branche l'image de `source` dans la fenêtre `vers`, et rend sa place dans `cadre`, sans déformation. None si elle est réduite ou vide.
pub unsafe fn enregistre(vers: HWND, source: isize, cadre: R) -> Option<(isize, R)> {
    if IsIconic(hw(source)).as_bool() { return None; }
    let t = DwmRegisterThumbnail(vers, hw(source)).ok()?;
    let sz = DwmQueryThumbnailSourceSize(t).unwrap_or_default();
    if sz.cx <= 0 || sz.cy <= 0 { oublie(t); return None; }
    Some((t, cadre.ajuste(sz.cx as f32, sz.cy as f32)))
}
/// Place et opacité ; sans `rc`, la place ne change pas.
pub unsafe fn regle(t: isize, rc: Option<RECT>, op: u8) {
    let mut p = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_VISIBLE | DWM_TNP_OPACITY, opacity: op, fVisible: TRUE, ..Default::default() };
    if let Some(r) = rc { p.dwFlags |= DWM_TNP_RECTDESTINATION; p.rcDestination = r; }
    let _ = DwmUpdateThumbnailProperties(t, &p);
}
pub unsafe fn oublie(t: isize) { let _ = DwmUnregisterThumbnail(t); }
/// Rectangle aux coins arrondis, pour découper la fenêtre des aperçus.
pub unsafe fn rond(r: &RECT, d: i32) -> HRGN { CreateRoundRectRgn(r.left, r.top, r.right + 1, r.bottom + 1, d, d) }
pub unsafe fn ajoute_rond(region: HRGN, r: &RECT, d: i32) {
    let q = rond(r, d);
    CombineRgn(Some(region), Some(region), Some(q), RGN_OR);
    let _ = DeleteObject(q.into());
}

/// Les aperçus posés sur un menu ouvert.
#[derive(Default)]
pub struct Miniatures { ids: Vec<isize>, vus: Vec<isize>, pos: (i32, i32, i32) }
impl Miniatures {
    /// `cadres` : fenêtre et place de chacune. `x`, `y`, `w`, `h` : le menu. Ne refait rien si rien n'a bougé.
    pub unsafe fn pose(&mut self, vign: HWND, cadres: &[(isize, R)], (x, y): (i32, i32), (w, h): (f32, f32), e: f32) {
        let pos = (x, y, (w * 10.0) as i32);
        let memes = cadres.iter().map(|c| c.0).eq(self.vus.iter().copied());
        if memes && (cadres.is_empty() || pos == self.pos) { return; }
        for t in self.ids.drain(..) { oublie(t); }
        self.vus = cadres.iter().map(|c| c.0).collect();
        self.pos = pos;
        if cadres.is_empty() { let _ = ShowWindow(vign, SW_HIDE); return; }
        let _ = SetWindowPos(vign, Some(HWND_TOPMOST), x, y, (w * e) as i32, (h * e) as i32, SWP_NOACTIVATE);
        let rg = CreateRectRgn(0, 0, 0, 0);
        for (f, cadre) in cadres {
            let Some((t, q)) = enregistre(vign, *f, *cadre) else { continue };
            let rc = RECT { left: (q.x * e) as i32, top: (q.y * e) as i32, right: (q.right() * e) as i32, bottom: (q.bottom() * e) as i32 };
            regle(t, Some(rc), 255);
            ajoute_rond(rg, &rc, (14.0 * e) as i32);
            self.ids.push(t);
        }
        SetWindowRgn(vign, Some(rg), true);
        if self.ids.is_empty() { let _ = ShowWindow(vign, SW_HIDE); } else { au_dessus(vign, SWP_SHOWWINDOW); }
    }
    pub unsafe fn retire(&mut self, vign: HWND) {
        for t in self.ids.drain(..) { oublie(t); }
        self.vus.clear();
        let _ = ShowWindow(vign, SW_HIDE);
    }
}
