//! Historique du presse-papiers. Tout reste en mémoire vive : rien n'est écrit sur le disque, et tout s'oublie à l'arrêt.
//! Un fil à part lit et écrit : une appli lente à répondre ne bloque pas la barre.
use crate::applis::hw;
use crate::gfx::Img;
use crate::util::{epoch, wz};
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::{CF_DIB, CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Genre { Texte, Image, Fichiers }
/// Ce que montre le menu ; les données complètes restent dans `Garde`.
#[derive(Clone)]
pub struct Item { pub id: u64, pub genre: Genre, pub titre: String, pub detail: String, pub quand: i64, pub mini: Option<std::sync::Arc<Img>>, pub fichier: String }
struct Garde { item: Item, formats: Vec<(u32, Vec<u8>)>, empreinte: u64 }
#[derive(Default)]
struct Etat { l: Vec<Garde>, courant: u64, suite: u64 }
static ETAT: Mutex<Etat> = Mutex::new(Etat { l: vec![], courant: 0, suite: 1 });
static FIL: AtomicIsize = AtomicIsize::new(0);
pub static ACTIF: AtomicBool = AtomicBool::new(false);
static REVEIL: Mutex<Option<Box<dyn Fn() + Send>>> = Mutex::new(None);

const MAX: usize = 25;
/// Une capture d'écran 4K pèse 33 Mo : au-delà de ce total, les plus anciennes partent.
const POIDS: usize = 64 << 20;
const M_RECOPIE: u32 = WM_APP + 1;

pub fn liste() -> (Vec<Item>, u64) { let e = ETAT.lock().unwrap(); (e.l.iter().map(|g| g.item.clone()).collect(), e.courant) }
/// Élément actuellement dans le presse-papiers.
pub fn tete() -> (u64, Option<Item>) { let e = ETAT.lock().unwrap(); (e.courant, e.l.iter().find(|g| g.item.id == e.courant).map(|g| g.item.clone())) }
/// Numéro de l'élément courant, sans rien copier.
pub fn courant() -> u64 { ETAT.lock().unwrap().courant }
pub fn nombre() -> usize { ETAT.lock().unwrap().l.len() }
pub fn oublie(id: u64) { ETAT.lock().unwrap().l.retain(|g| g.item.id != id); }
pub fn vide() { ETAT.lock().unwrap().l.clear(); }
pub fn recopie(id: u64) { unsafe { let _ = PostMessageW(Some(hw(FIL.load(Relaxed))), M_RECOPIE, WPARAM(id as usize), LPARAM(0)); } }
/// Pour les images d'essai.
pub fn impose(l: Vec<Item>) { let mut e = ETAT.lock().unwrap(); e.courant = l.first().map(|i| i.id).unwrap_or(0); e.l = l.into_iter().map(|item| Garde { item, formats: vec![], empreinte: 0 }).collect(); }

pub fn demarre(reveil: impl Fn() + Send + 'static) {
    *REVEIL.lock().unwrap() = Some(Box::new(reveil));
    std::thread::spawn(|| unsafe {
        let hi: HINSTANCE = GetModuleHandleW(None).unwrap().into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(p_presse), hInstance: hi, lpszClassName: w!("IlotsPresse"), ..Default::default() });
        let Ok(h) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("IlotsPresse"), w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(hi), None) else { return };
        FIL.store(h.0 as isize, Relaxed);
        if AddClipboardFormatListener(h).is_err() { crate::config::journal("presse-papiers : écoute impossible"); return; }
        // ce qui est déjà copié au lancement compte aussi
        SetTimer(Some(h), 1, 300, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 { DispatchMessageW(&m); }
    });
}
unsafe extern "system" fn p_presse(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        // certaines applis copient en plusieurs fois : on attend qu'elles aient fini
        WM_CLIPBOARDUPDATE => { SetTimer(Some(h), 1, 70, None); }
        WM_TIMER => { let _ = KillTimer(Some(h), 1); if ACTIF.load(Relaxed) && releve(h) { reveille(); } }
        M_RECOPIE => { if pose(h, w.0 as u64) { reveille(); } }
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
fn reveille() { if let Some(f) = &*REVEIL.lock().unwrap() { f(); } }

/// Le presse-papiers n'a qu'un lecteur à la fois : on insiste un peu.
unsafe fn ouvre(h: HWND) -> bool {
    for _ in 0..12 { if OpenClipboard(Some(h)).is_ok() { return true; } std::thread::sleep(Duration::from_millis(25)); }
    false
}
unsafe fn octets(f: u32, max: usize) -> Option<Vec<u8>> {
    if IsClipboardFormatAvailable(f).is_err() { return None; }
    let g = HGLOBAL(GetClipboardData(f).ok()?.0);
    let n = GlobalSize(g);
    if n == 0 || n > max { return None; }
    let p = GlobalLock(g) as *const u8;
    if p.is_null() { return None; }
    let v = std::slice::from_raw_parts(p, n).to_vec();
    let _ = GlobalUnlock(g);
    Some(v)
}
unsafe fn format(n: PCWSTR) -> u32 { RegisterClipboardFormatW(n) }
/// Un gestionnaire de mots de passe marque ce qu'il copie : ces marques-là, on les respecte.
unsafe fn secret() -> bool {
    if IsClipboardFormatAvailable(format(w!("ExcludeClipboardContentFromMonitorProcessing"))).is_ok() || IsClipboardFormatAvailable(format(w!("Clipboard Viewer Ignore"))).is_ok() { return true; }
    octets(format(w!("CanIncludeInClipboardHistory")), 64).map(|v| v.iter().take(4).all(|b| *b == 0)).unwrap_or(false)
}
unsafe fn releve(h: HWND) -> bool {
    if !ouvre(h) { return false; }
    let r = lit();
    let _ = CloseClipboard();
    let Some((genre, titre, detail, fichier, formats)) = r else { return false };
    let mut c = std::collections::hash_map::DefaultHasher::new();
    // la mise en forme peut changer d'une copie à l'autre ; le contenu principal décide
    formats[0].hash(&mut c);
    let empreinte = c.finish();
    // le gros du travail se fait avant de prendre le verrou : l'affichage n'attend pas
    let connu = ETAT.lock().unwrap().l.iter().any(|g| g.empreinte == empreinte);
    let mini = (!connu && genre == Genre::Image).then(|| miniature(&formats[0].1)).flatten().map(std::sync::Arc::new);
    let mut e = ETAT.lock().unwrap();
    if let Some(i) = e.l.iter().position(|g| g.empreinte == empreinte) {
        // déjà là : il remonte en tête
        let mut g = e.l.remove(i);
        g.item.quand = epoch(); g.formats = formats;
        e.courant = g.item.id;
        e.l.insert(0, g);
        return true;
    }
    let id = e.suite; e.suite += 1; e.courant = id;
    e.l.insert(0, Garde { item: Item { id, genre, titre, detail, quand: epoch(), mini, fichier }, formats, empreinte });
    e.l.truncate(MAX);
    let mut somme = 0;
    let mut n = 0;
    e.l.retain(|g| { somme += g.formats.iter().map(|f| f.1.len()).sum::<usize>(); n += 1; n == 1 || somme <= POIDS });
    true
}
type Lu = (Genre, String, String, String, Vec<(u32, Vec<u8>)>);
unsafe fn lit() -> Option<Lu> {
    if IsClipboardFormatAvailable(format(w!("IlotsHistorique"))).is_ok() || secret() { return None; }
    let (hd, tx, im) = (CF_HDROP.0 as u32, CF_UNICODETEXT.0 as u32, CF_DIB.0 as u32);
    if let Some(v) = octets(hd, 4 << 20) {
        let d = HDROP(GetClipboardData(hd).ok()?.0);
        let n = DragQueryFileW(d, u32::MAX, None);
        let mut b = [0u16; 1024];
        DragQueryFileW(d, 0, Some(&mut b));
        let p = wz(&b);
        let nom = |p: &str| p.trim_end_matches('\\').rsplit('\\').next().unwrap_or(p).to_string();
        let (t, q) = if n > 1 { (format!("{} et {} autre{}", nom(&p), n - 1, if n > 2 { "s" } else { "" }), format!("{n} fichiers")) } else { (nom(&p), "Fichier".to_string()) };
        let mut f = vec![(hd, v)];
        // « couper » ou « copier » : sans cette précision, recoller pourrait déplacer
        let e = format(w!("Preferred DropEffect"));
        if octets(e, 64).is_some() { f.push((e, 1u32.to_le_bytes().to_vec())); }
        return Some((Genre::Fichiers, t, q, p, f));
    }
    if let Some(v) = octets(tx, 4 << 20) {
        let u: Vec<u16> = v.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let s = wz(&u);
        if !s.trim().is_empty() {
            let mut t: String = s.split_whitespace().take(60).collect::<Vec<_>>().join(" ");
            if t.chars().count() > 220 { t = t.chars().take(220).collect(); }
            let (l, c) = (s.trim_end().lines().count(), s.chars().count());
            let d = if l > 1 { format!("{l} lignes") } else if s.trim().starts_with("http") && !s.trim().contains(' ') { "Lien".into() } else if c > 60 { format!("{c} caractères") } else { "Texte".into() };
            let mut f = vec![(tx, u[..u.iter().position(|x| *x == 0).unwrap_or(u.len())].iter().chain([&0]).flat_map(|x| x.to_le_bytes()).collect())];
            // la mise en forme suit, pour recoller dans Word comme l'original
            for n in [format(w!("HTML Format")), format(w!("Rich Text Format"))] { if let Some(v) = octets(n, 2 << 20) { f.push((n, v)); } }
            return Some((Genre::Texte, t, d, String::new(), f));
        }
    }
    let v = octets(im, 140 << 20)?;
    let (w, h) = dimensions(&v)?;
    Some((Genre::Image, "Image".into(), format!("{w} × {h}"), String::new(), vec![(im, v)]))
}
fn dimensions(v: &[u8]) -> Option<(i32, i32)> {
    let e = |o: usize| v.get(o..o + 4).map(|b| i32::from_le_bytes(b.try_into().unwrap()));
    let (t, w, h) = (e(0)?, e(4)?, e(8)?.checked_abs()?);
    (t >= 40 && w > 0 && h > 0 && w < 40_000 && h < 40_000).then_some((w, h))
}
/// Début des pixels dans l'image : après l'en-tête, les masques et la palette. None si elle est tronquée.
fn debut_pixels(v: &[u8]) -> Option<usize> {
    let (w, h) = dimensions(v)?;
    let u = |o: usize, n: usize| v.get(o..o + n).map(|b| b.iter().rev().fold(0u64, |a, x| a << 8 | *x as u64) as usize);
    let (t, bits, comp, coul, taille) = (u(0, 4)?, u(14, 2)?, u(16, 4)?, u(32, 4)?, u(20, 4)?);
    let pal = if bits <= 8 { if coul == 0 { 1 << bits } else { coul.min(256) } } else { coul.min(256) };
    let d = t.checked_add(if t == 40 { match comp { 3 => 12, 6 => 16, _ => 0 } } else { 0 })? + pal * 4;
    let besoin = if comp == 0 || comp == 3 || comp == 6 { (w as usize * bits).div_ceil(32) * 4 * h as usize } else { taille };
    (besoin > 0 && d.checked_add(besoin)? <= v.len()).then_some(d)
}
/// Petite version pour le menu, dessinée par Windows : tous les formats de pixels passent.
unsafe fn miniature(v: &[u8]) -> Option<Img> {
    let d = debut_pixels(v)?;
    let (w, h) = dimensions(v)?;
    let k = (176.0 / w as f32).min(112.0 / h as f32).min(1.0);
    let (tw, th) = (((w as f32 * k) as i32).max(1), ((h as f32 * k) as i32).max(1));
    let dc = CreateCompatibleDC(None);
    let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: tw, biHeight: -th, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    let mut p = std::ptr::null_mut();
    let Ok(b) = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut p, None, 0) else { let _ = DeleteDC(dc); return None };
    let vieux = SelectObject(dc, b.into());
    SetStretchBltMode(dc, HALFTONE);
    let n = StretchDIBits(dc, 0, 0, tw, th, 0, 0, w, h, Some(v.as_ptr().add(d) as _), v.as_ptr() as *const BITMAPINFO, DIB_RGB_COLORS, SRCCOPY);
    let _ = GdiFlush();
    let r = (n > 0).then(|| {
        let mut px = std::slice::from_raw_parts(p as *const u8, (tw * th * 4) as usize).to_vec();
        for c in px.chunks_exact_mut(4) { c[3] = 255; }
        Img { w: tw as u32, h: th as u32, px }
    });
    SelectObject(dc, vieux);
    let _ = DeleteObject(b.into());
    let _ = DeleteDC(dc);
    r
}
unsafe fn donne(f: u32, v: &[u8]) -> bool {
    let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, v.len()) else { return false };
    let p = GlobalLock(g) as *mut u8;
    if p.is_null() { let _ = GlobalFree(Some(g)); return false; }
    std::ptr::copy_nonoverlapping(v.as_ptr(), p, v.len());
    let _ = GlobalUnlock(g);
    if SetClipboardData(f, Some(HANDLE(g.0))).is_err() { let _ = GlobalFree(Some(g)); return false; }
    true
}
/// Remet un élément dans le presse-papiers, avec sa mise en forme.
unsafe fn pose(h: HWND, id: u64) -> bool {
    let Some(f) = ETAT.lock().unwrap().l.iter().find(|g| g.item.id == id).map(|g| g.formats.clone()) else { return false };
    if !ouvre(h) { return false; }
    let mut ok = EmptyClipboard().is_ok();
    if ok { ok = f.iter().map(|(n, v)| donne(*n, v)).fold(false, |a, b| a | b); }
    // notre marque : cette copie-là vient de l'historique, inutile de la relever
    donne(format(w!("IlotsHistorique")), &[1]);
    let _ = CloseClipboard();
    if ok { ETAT.lock().unwrap().courant = id; }
    ok
}
