use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn epoch() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0) }
pub fn heure() -> SYSTEMTIME { unsafe { GetLocalTime() } }
pub fn heure_locale() -> (i64, i32, i32, i32, i32, i32, i32) { let t = heure(); (epoch(), t.wYear as i32, t.wMonth as i32, t.wDay as i32, t.wHour as i32, t.wMinute as i32, t.wSecond as i32) }
pub fn maintenant() -> String {
    let t = heure();
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}
pub fn wz(b: &[u16]) -> String { String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]) }
pub fn hs(s: &str) -> HSTRING { HSTRING::from(s) }

pub const JOURS: [&str; 7] = ["dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi"];
pub const MOIS: [&str; 12] = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];
/// 0 = lundi.
pub fn jour_semaine(a: i32, m: i32, j: i32) -> i32 {
    let t = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let a = if m < 3 { a - 1 } else { a };
    ((a + a / 4 - a / 100 + a / 400 + t[(m - 1) as usize] + j) % 7 + 6) % 7
}
pub fn jours_du_mois(a: i32, m: i32) -> i32 {
    match m { 2 => if (a % 4 == 0 && a % 100 != 0) || a % 400 == 0 { 29 } else { 28 }, 4 | 6 | 9 | 11 => 30, _ => 31 }
}
pub fn duree(s: i64) -> String {
    let s = s.max(0);
    if s >= 86400 { format!("{} j {} h", s / 86400, s % 86400 / 3600) }
    else if s >= 3600 { format!("{} h {:02}", s / 3600, s % 3600 / 60) }
    else if s >= 60 { format!("{} min", s / 60) } else { "moins d’une minute".into() }
}
pub fn chrono(s: f64) -> String {
    let s = s.max(0.0) as i64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}
pub fn virg(v: f64, d: usize) -> String { format!("{:.*}", d, v).replace('.', ",") }
pub fn debit(o: f64) -> String {
    if o >= 1e6 { format!("{} Mo/s", virg(o / 1e6, 1)) } else { format!("{} Ko/s", virg(o / 1e3, 0)) }
}
pub fn milliers(n: u64) -> String {
    if n >= 1_000_000 { format!("{} M", virg(n as f64 / 1e6, 1)) } else if n >= 1000 { format!("{} k", virg(n as f64 / 1e3, 0)) } else { n.to_string() }
}

/// Lance hors du fil d'affichage : un lancement lent ne fige jamais la barre.
pub fn lance(cible: String, args: String) {
    std::thread::spawn(move || unsafe {
        use windows::Win32::System::Com::*;
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let r = ShellExecuteW(None, None, &hs(&cible), &hs(&args), None, SW_SHOWNORMAL);
        if r.0 as isize <= 32 { crate::config::journal(&format!("lancement impossible ({}) : {cible}", r.0 as isize)); }
        CoUninitialize();
    });
}
/// Raccourci clavier système, par exemple Win+S.
pub fn touches(l: &[VIRTUAL_KEY]) {
    let k = |v: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: v, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, time: 0, dwExtraInfo: 0 } },
    };
    let mut e: Vec<INPUT> = l.iter().map(|v| k(*v, false)).collect();
    e.extend(l.iter().rev().map(|v| k(*v, true)));
    unsafe { SendInput(&e, std::mem::size_of::<INPUT>() as i32); }
}
pub fn classe(h: HWND) -> String { let mut b = [0u16; 128]; let n = unsafe { GetClassNameW(h, &mut b) }; String::from_utf16_lossy(&b[..n.max(0) as usize]) }

/// Minuscules sans accents, pour comparer ce qu'on tape.
pub fn sans_accent(s: &str) -> String {
    s.to_lowercase().chars().map(|c| match c { 'à' | 'â' | 'ä' => 'a', 'é' | 'è' | 'ê' | 'ë' => 'e', 'î' | 'ï' => 'i', 'ô' | 'ö' => 'o', 'ù' | 'û' | 'ü' => 'u', 'ç' => 'c', c => c }).collect()
}

/// Empreinte d'une image, pour la reconnaître dans le cache.
pub fn graine_px(px: &[u8]) -> u64 { px.iter().fold(0xcbf29ce484222325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3)) }

/// Le bouton principal de la souris, même pour un gaucher qui a inversé les boutons.
pub fn clic_gauche() -> i32 { if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { 2 } else { 1 } }
static ANIME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
/// « Effets d'animation » de Windows : s'ils sont coupés, tout se place d'un coup.
pub fn anime() -> bool { ANIME.load(std::sync::atomic::Ordering::Relaxed) }
pub fn lit_anime() {
    let mut b = windows::core::BOOL(1);
    if unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut b as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) }.is_ok() { ANIME.store(b.as_bool(), std::sync::atomic::Ordering::Relaxed); }
}
/// Portable débranché.
pub fn sur_pile() -> bool { let mut s = windows::Win32::System::Power::SYSTEM_POWER_STATUS::default(); unsafe { windows::Win32::System::Power::GetSystemPowerStatus(&mut s).is_ok() && s.ACLineStatus == 0 } }
