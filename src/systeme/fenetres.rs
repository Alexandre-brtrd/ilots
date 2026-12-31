//! Les fenêtres des autres applis, les écrans, et le premier plan.
use super::image::Dib;
use crate::socle::formats::*;
use std::collections::HashMap;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

pub fn hw(h: isize) -> HWND { HWND(h as *mut _) }
pub unsafe fn cloaked(h: HWND) -> bool {
    let mut c = 0u32;
    DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut c as *mut _ as _, 4).is_ok() && c != 0
}
pub fn classe(h: HWND) -> String { let mut b = [0u16; 128]; let n = unsafe { GetClassNameW(h, &mut b) }; String::from_utf16_lossy(&b[..n.max(0) as usize]) }
pub unsafe extern "system" fn enumere(h: HWND, l: LPARAM) -> BOOL { (*(l.0 as *mut Vec<HWND>)).push(h); TRUE }
/// Fenêtres de premier niveau, de la plus haute à la plus basse.
pub unsafe fn toutes() -> Vec<HWND> { let mut v: Vec<HWND> = vec![]; let _ = EnumWindows(Some(enumere), LPARAM(&mut v as *mut _ as isize)); v }
/// Vraie fenêtre d'appli, à l'écran ou réduite.
pub unsafe fn fenetre_visible(h: HWND) -> bool {
    let mut r = RECT::default();
    let mut c = [0u16; 64];
    let n = GetClassNameW(h, &mut c) as usize;
    let c = String::from_utf16_lossy(&c[..n]);
    // une fenêtre rangée sur un autre bureau virtuel compte ; une appli du Store suspendue, non
    let store = c == "ApplicationFrameWindow" || c == "Windows.UI.Core.CoreWindow";
    IsWindowVisible(h).as_bool() && !(store && cloaked(h))
        && (IsIconic(h).as_bool() || (GetWindowRect(h, &mut r).is_ok() && r.right - r.left > 20 && r.bottom - r.top > 20))
}
pub unsafe fn montrable(h: HWND) -> bool {
    if !IsWindowVisible(h).as_bool() { return false; }
    let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
    if ex & WS_EX_TOOLWINDOW.0 != 0 { return false; }
    let app = ex & WS_EX_APPWINDOW.0 != 0;
    if !app && (ex & WS_EX_NOACTIVATE.0 != 0 || GetWindow(h, GW_OWNER).map(|o| !o.is_invalid()).unwrap_or(false)) { return false; }
    GetWindowTextLengthW(h) > 0 && !cloaked(h) && !matches!(classe(h).as_str(), "Progman" | "WorkerW" | "Windows.UI.Core.CoreWindow")
}
/// Un jeu ou une vidéo couvre-t-il cet écran ? (`f` = fenêtre la plus haute de l'écran)
pub unsafe fn plein_ecran(ecran: isize, rc: RECT, liste: &[HWND]) -> bool {
    let moi = std::process::id();
    for &h in liste {
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || cloaked(h) { continue; }
        if MonitorFromWindow(h, MONITOR_DEFAULTTONULL).0 as isize != ecran { continue; }
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == moi { continue; }
        let mut r = RECT::default();
        let _ = GetWindowRect(h, &mut r);
        if r.right - r.left < 8 || r.bottom - r.top < 8 { continue; }
        let st = GetWindowLongPtrW(h, GWL_STYLE) as u32;
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        // superpositions transparentes (Discord, Adrenalin, OBS...) et fenêtres d'outil : on regarde dessous
        if ex & (WS_EX_TRANSPARENT.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0 { continue; }
        if matches!(
            classe(h).as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Windows.UI.Core.CoreWindow" | "XamlExplorerHostIslandWindow"
        ) { continue; }
        let couvre = r.left <= rc.left && r.top <= rc.top && r.right >= rc.right && r.bottom >= rc.bottom;
        // une fenêtre agrandie normale garde sa barre de titre : ce n'est pas du plein écran
        return couvre && !(st & WS_MAXIMIZE.0 != 0 && st & WS_CAPTION.0 == WS_CAPTION.0);
    }
    false
}
/// Fenêtre agrandie de cet écran, même si une petite fenêtre est posée dessus.
pub unsafe fn agrandie(ecran: isize, liste: &[HWND]) -> Option<HWND> {
    liste.iter().copied()
        .find(|&h| IsWindowVisible(h).as_bool() && IsZoomed(h).as_bool() && !IsIconic(h).as_bool() && MonitorFromWindow(h, MONITOR_DEFAULTTONULL).0 as isize == ecran && montrable(h))
}
/// Couleur dominante d'une bande de l'écran, en (r, v, b).
pub unsafe fn couleur_bande(x: i32, y: i32, w: i32) -> Option<(u8, u8, u8)> {
    if w <= 0 { return None; }
    let ec = GetDC(None);
    let mut d = Dib::neuve(w, 1);
    let lu = BitBlt(d.dc, 0, 0, w, 1, Some(ec), x, y, SRCCOPY).is_ok();
    ReleaseDC(None, ec);
    if !lu { return None; }
    // la teinte la plus fréquente, pas la moyenne : du texte ou une barre de défilement ne la salit pas
    let mut n: HashMap<(u8, u8, u8), (u32, [u32; 3])> = HashMap::new();
    for c in d.pixels().chunks_exact(4) {
        let e = n.entry((c[2] >> 3, c[1] >> 3, c[0] >> 3)).or_default();
        e.0 += 1;
        for k in 0..3 { e.1[k] += c[2 - k] as u32; }
    }
    n.values().max_by_key(|e| e.0).map(|e| ((e.1[0] / e.0) as u8, (e.1[1] / e.0) as u8, (e.1[2] / e.0) as u8))
}
/// Une fenêtre bloquée par sa boîte de dialogue ne répond pas : c'est la boîte qu'il faut montrer.
pub unsafe fn dialogue(h: HWND) -> HWND { let p = GetLastActivePopup(h); if p != h && IsWindowVisible(p).as_bool() { p } else { h } }
pub unsafe fn active(h: HWND) {
    if IsIconic(h).as_bool() { let _ = ShowWindowAsync(h, SW_RESTORE); }
    let h = dialogue(h);
    if IsIconic(h).as_bool() { let _ = ShowWindowAsync(h, SW_RESTORE); }
    if !SetForegroundWindow(h).as_bool() { SwitchToThisWindow(h, true); }
}
/// Windows réserve le premier plan à l'appli active : on se rattache à elle le temps de `f`.
unsafe fn attache(f: impl FnOnce()) {
    let (moi, lui) = (GetCurrentThreadId(), GetWindowThreadProcessId(GetForegroundWindow(), None));
    if lui == 0 || lui == moi || !AttachThreadInput(moi, lui, true).as_bool() { return; }
    f();
    let _ = AttachThreadInput(moi, lui, false);
}
/// Met devant la fenêtre d'une autre appli, ou sa boîte de dialogue.
pub unsafe fn premier_plan(h: HWND) {
    let h = dialogue(h);
    if IsIconic(h).as_bool() { let _ = ShowWindowAsync(h, SW_RESTORE); }
    if SetForegroundWindow(h).as_bool() && GetForegroundWindow() == h { return; }
    attache(|| { let _ = BringWindowToTop(h); let _ = SetForegroundWindow(h); });
    if GetForegroundWindow() != h { SwitchToThisWindow(h, true); }
}
/// Donne le clavier à l'une de nos fenêtres.
pub unsafe fn prend_clavier(h: HWND) {
    if !SetForegroundWindow(h).as_bool() || GetForegroundWindow() != h { attache(|| { let _ = SetForegroundWindow(h); }); }
    let _ = SetFocus(Some(h));
}
/// Vrai si aucune session verrouillée ni demande d'administrateur ne couvre le bureau.
pub unsafe fn bureau_ouvert() -> bool {
    use windows::Win32::System::StationsAndDesktops::*;
    OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_ACCESS_FLAGS(1)).map(|d| { let _ = CloseDesktop(d); }).is_ok()
}
pub unsafe fn passe_devant(h: HWND) {
    if SetForegroundWindow(h).as_bool() && GetForegroundWindow() == h { return; }
    // Windows refuse parfois : elle passe au moins par-dessus les autres
    for z in [HWND_TOPMOST, HWND_NOTOPMOST] { let _ = SetWindowPos(h, Some(z), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW); }
}

// ---- écrans ----
/// `nom` : nom du périphérique, stable d'un démarrage à l'autre. `travail` : sans les barres.
#[derive(Clone)]
pub struct Ecran { pub id: isize, pub rc: RECT, pub travail: RECT, pub ech: f32, pub principal: bool, pub nom: String }
pub unsafe fn ecran(m: HMONITOR) -> Option<Ecran> {
    let mut i = MONITORINFOEXW::default();
    i.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if !GetMonitorInfoW(m, &mut i as *mut _ as _).as_bool() { return None; }
    let (mut dx, mut dy) = (96, 96);
    let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    let n = i.monitorInfo;
    Some(Ecran { id: m.0 as isize, rc: n.rcMonitor, travail: n.rcWork, ech: dx as f32 / 96.0, principal: n.dwFlags & 1 != 0, nom: wz(&i.szDevice) })
}
pub unsafe fn ecrans() -> Vec<Ecran> {
    unsafe extern "system" fn f(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL { (*(l.0 as *mut Vec<HMONITOR>)).push(m); TRUE }
    let mut v: Vec<HMONITOR> = vec![];
    let _ = EnumDisplayMonitors(None, None, Some(f), LPARAM(&mut v as *mut _ as isize));
    v.into_iter().filter_map(|m| ecran(m)).collect()
}
/// Position de la souris. Windows la refuse par moments (demande d'administrateur, verrouillage) : on garde alors la dernière.
pub unsafe fn souris() -> POINT {
    thread_local! { static VUE: std::cell::Cell<POINT> = const { std::cell::Cell::new(POINT { x: i32::MIN, y: 0 }) }; }
    let mut p = POINT::default();
    if GetCursorPos(&mut p).is_ok() { VUE.set(p); }
    VUE.get()
}
pub fn dedans(r: &RECT, p: POINT) -> bool { p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom }
