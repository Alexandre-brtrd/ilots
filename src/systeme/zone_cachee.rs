//! Zone de notification (« applis cachées »). Les applis envoient leur icône à la fenêtre Shell_TrayWnd :
//! on en crée une devant celle d'Explorer, on garde une copie de chaque icône et on lui transmet tout.
use super::{fenetres::hw, image::hicon_img};
use crate::socle::{fichiers::windir, formats::wz};
use crate::systeme::{barre_windows::vraie_barre, image::Img, nos_fenetres::*};
use std::cell::RefCell;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

#[repr(C)] #[derive(Clone, Copy)]
pub struct Nid32 {
    pub taille: u32, pub hwnd: u32, pub id: u32, pub flags: u32, pub msg: u32, pub icone: u32, pub bulle: [u16; 128],
    pub etat: u32, pub masque: u32, pub info: [u16; 256], pub version: u32, pub titre: [u16; 64], pub iflags: u32, pub guid: [u32; 4], pub bicone: u32,
}
#[repr(C)] #[derive(Clone, Copy)]
pub struct Envoi { pub signature: u32, pub ordre: u32, pub nid: Nid32 }
#[derive(Clone)]
pub struct Icone {
    pub hwnd: isize, pub id: u32, pub guid: [u32; 4], pub msg: u32, pub version: u32, pub nom: String, pub cachee: bool, pub pid: u32,
    pub exe: String, pub img: Option<(u64, std::sync::Arc<(Img, Img)>)>
}
#[derive(Default)]
struct Etat { h: isize, vraie: isize, l: Vec<Icone>, n: u64, avis: isize }
thread_local!(static Z: RefCell<Etat> = RefCell::new(Etat::default()));
pub unsafe fn cree(avis: HWND) {
    let hi = GetModuleHandleW(None).unwrap();
    let c = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: CLASSE_ZONE, ..Default::default() };
    RegisterClassW(&c);
    let vraie = vraie_barre().map(|h| h.0 as isize).unwrap_or(0);
    let Ok(h) = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, CLASSE_ZONE, None, WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None
    ) else { return };
    let _ = CreateWindowExW(WINDOW_EX_STYLE(0), w!("Static"), None, WS_CHILD, 0, 0, 0, 0, Some(h), None, Some(hi.into()), None);
    // les applis lancées en administrateur ou en mode restreint doivent aussi pouvoir nous écrire
    for m in [WM_COPYDATA, WM_COMMAND, WM_USER] { let _ = ChangeWindowMessageFilterEx(h, m, MSGFLT_ALLOW, None); }
    Z.with(|z| { let mut z = z.borrow_mut(); z.h = h.0 as isize; z.vraie = vraie; z.avis = avis.0 as isize; });
    devant();
    // demande à toutes les applis de renvoyer leur icône
    let _ = SendNotifyMessageW(HWND_BROADCAST, RegisterWindowMessageW(w!("TaskbarCreated")), WPARAM(0), LPARAM(0));
}
pub unsafe fn detruit() {
    let h = Z.with(|z| { let mut z = z.borrow_mut(); z.l.clear(); std::mem::take(&mut z.h) });
    if h != 0 { let _ = DestroyWindow(hw(h)); }
}
/// Reste la première Shell_TrayWnd trouvée par Windows, et suit un redémarrage d'Explorer.
pub unsafe fn devant() {
    let (h, v) = Z.with(|z| { let z = z.borrow(); (z.h, z.vraie) });
    if h == 0 { return; }
    if FindWindowW(CLASSE_ZONE, None).map(|x| x.0 as isize) != Ok(h) { au_dessus(hw(h), SET_WINDOW_POS_FLAGS(0)); }
    if v == 0 || !IsWindow(Some(hw(v))).as_bool() { let n = vraie_barre().map(|h| h.0 as isize).unwrap_or(0); Z.with(|z| z.borrow_mut().vraie = n); }
    // applis fermées sans retirer leur icône
    Z.with(|z| z.borrow_mut().l.retain(|i| IsWindow(Some(hw(i.hwnd))).as_bool()));
}
pub fn liste() -> Vec<Icone> { Z.with(|z| z.borrow().l.iter().filter(|i| !i.cachee && (i.img.is_some() || !i.nom.is_empty())).cloned().collect()) }
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_DESTROY || m == WM_NCCREATE || m == WM_NCDESTROY || m == WM_CREATE || m == WM_WINDOWPOSCHANGING || m == WM_WINDOWPOSCHANGED || m == WM_NCCALCSIZE || m == WM_GETMINMAXINFO || m == WM_NULL || m == WM_CLOSE {
        return if m == WM_CLOSE { LRESULT(0) } else { DefWindowProcW(h, m, w, l) };
    }
    let vraie = Z.with(|z| z.try_borrow().map(|z| z.vraie).unwrap_or(0));
    if m == WM_COPYDATA {
        let c = &*(l.0 as *const COPYDATASTRUCT);
        let mut ok = false;
        if c.dwData == 1 && !c.lpData.is_null() && c.cbData as usize >= 8 + 24 {
            // certaines applis envoient une structure plus courte : on complète par des zéros
            let mut e: Envoi = std::mem::zeroed();
            std::ptr::copy_nonoverlapping(c.lpData as *const u8, &mut e as *mut _ as *mut u8, (c.cbData as usize).min(std::mem::size_of::<Envoi>()));
            if e.signature == 0x34753423 { ok = recoit(&e); }
        }
        let mut r = 0usize;
        if vraie != 0 { SendMessageTimeoutW(hw(vraie), m, w, l, SMTO_ABORTIFHUNG, 1000, Some(&mut r)); }
        return LRESULT(if ok { 1 } else { r as isize });
    }
    if vraie != 0 && (m == WM_COMMAND || m >= WM_USER) {
        let mut r = 0usize;
        SendMessageTimeoutW(hw(vraie), m, w, l, SMTO_ABORTIFHUNG, 1000, Some(&mut r));
        return LRESULT(r as isize);
    }
    DefWindowProcW(h, m, w, l)
}
/// Taille d'origine de l'image, pour la copier sans l'agrandir ni la réduire.
unsafe fn taille_icone(h: HICON) -> i32 {
    use windows::Win32::Graphics::Gdi::*;
    let mut i = ICONINFO::default();
    if GetIconInfo(h, &mut i).is_err() { return 32; }
    let mut b = BITMAP::default();
    let src = if i.hbmColor.is_invalid() { i.hbmMask } else { i.hbmColor };
    GetObjectW(src.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as _));
    let _ = DeleteObject(i.hbmColor.into());
    let _ = DeleteObject(i.hbmMask.into());
    if b.bmWidth > 0 { b.bmWidth.clamp(16, 64) } else { 32 }
}
unsafe fn recoit(e: &Envoi) -> bool {
    let n = &e.nid;
    let hwnd = n.hwnd as i32 as isize;
    let guid = if n.flags & 0x20 != 0 { n.guid } else { [0; 4] };
    // l'image se copie tout de suite : l'appli peut la détruire dès notre réponse
    let img = if e.ordre <= 1 && n.flags & 2 != 0 && n.icone != 0 {
        hicon_img(
            HICON(n.icone as i32 as isize as *mut _), taille_icone(HICON(n.icone as i32 as isize as *mut _))
        ).filter(|i| i.px.chunks_exact(4).any(|c| c[3] > 8)).map(|i| { let g = i.nb(); std::sync::Arc::new((i, g)) })
    } else { None };
    let mut pid = 0;
    GetWindowThreadProcessId(hw(hwnd), Some(&mut pid));
    // les icônes de Windows lui-même gardent leur image : leur programme n'a pas de logo parlant
    let connu = Z.with(|z| z.try_borrow().map(|z| z.l.iter().any(|i| i.pid == pid)).unwrap_or(true));
    let exe = if connu && e.ordre != 0 { String::new() } else {
        crate::systeme::processus::chemin_exe(pid).filter(|x| !x.to_lowercase().starts_with(&format!("{}\\", windir().to_lowercase()))).unwrap_or_default()
    };
    let (ok, avis) = Z.with(|z| {
        let Ok(mut z) = z.try_borrow_mut() else { return (false, 0) };
        let p = z.l.iter().position(|i| (guid != [0; 4] && i.guid == guid) || (guid == [0; 4] && i.hwnd == hwnd && i.id == n.id));
        let ok = match e.ordre {
            0 | 1 => {
                let p = match p {
                    Some(p) => p,
                    // une modification d'une icône inconnue vaut création, sauf sans image
                    None if e.ordre == 0 || img.is_some() => {
                        z.l.push(Icone { hwnd, id: n.id, guid, msg: 0, version: 0, nom: String::new(), cachee: false, pid: 0, exe: String::new(), img: None });
                        z.l.len() - 1
                    }
                    None => return (false, 0),
                };
                z.n += 1;
                let num = z.n;
                let i = &mut z.l[p];
                i.hwnd = hwnd; i.id = n.id;
                if i.pid != pid { i.pid = pid; i.exe = exe.clone(); }
                if n.flags & 1 != 0 { i.msg = n.msg; }
                if let Some(x) = img { i.img = Some((num, x)); }
                if n.flags & 4 != 0 { i.nom = wz(&n.bulle); }
                if n.flags & 8 != 0 && n.masque & 1 != 0 { i.cachee = n.etat & 1 != 0; }
                true
            }
            2 => { if let Some(p) = p { z.l.remove(p); } p.is_some() }
            4 => { if let Some(p) = p { z.l[p].version = n.version; } p.is_some() }
            _ => false,
        };
        (ok, z.avis)
    });
    if avis != 0 { let _ = PostMessageW(Some(hw(avis)), WM_ZONE, WPARAM(0), LPARAM(0)); }
    ok
}
/// Transmet un clic à l'appli. `ms` : WM_LBUTTONUP, WM_RBUTTONUP...
pub unsafe fn clic(i: &Icone, ms: &[u32]) {
    let h = hw(i.hwnd);
    let mut pid = 0;
    GetWindowThreadProcessId(h, Some(&mut pid));
    let _ = AllowSetForegroundWindow(pid);
    let mut p = POINT::default();
    let _ = GetCursorPos(&mut p);
    let pos = ((p.y as u16 as usize) << 16) | p.x as u16 as usize;
    for &m in ms {
        let mut l = vec![m];
        if i.version >= 3 { if m == WM_RBUTTONUP { l.push(WM_CONTEXTMENU); } if m == WM_LBUTTONUP { l.push(WM_USER); } } // NIN_SELECT
        for m in l {
            let (w, lp) = if i.version >= 4 { (pos, ((i.id as u16 as isize) << 16) | m as isize) } else { (i.id as usize, m as isize) };
            let _ = SendNotifyMessageW(h, i.msg, WPARAM(w), LPARAM(lp));
        }
    }
}
