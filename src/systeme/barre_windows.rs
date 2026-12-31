//! La barre de Windows : on la masque, on la garde cachée, et le gardien la rend si Îlots disparaît.
use super::processus::{chemin_exe, enfant};
use crate::socle::fichiers::*;
use crate::systeme::nos_fenetres::*;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

fn temoin() -> std::path::PathBuf { dossier().join("barre-windows-masquee.txt") }
/// La vraie barre de Windows, en ignorant la zone de notification que nous simulons.
pub unsafe fn vraie_barre() -> Option<HWND> {
    let mut h = None;
    loop {
        match FindWindowExW(None, h, CLASSE_ZONE, None) {
            Ok(x) if !x.is_invalid() => {
                let mut pid = 0;
                GetWindowThreadProcessId(x, Some(&mut pid));
                if pid != GetCurrentProcessId() && !est_ilots(pid) { return Some(x); }
                h = Some(x);
            }
            _ => return None,
        }
    }
}
unsafe fn est_ilots(pid: u32) -> bool {
    chemin_exe(pid).map(|n| n.to_lowercase().ends_with("ilots.exe")).unwrap_or(false)
}
pub unsafe fn secondaires() -> Vec<HWND> {
    let mut v = vec![];
    let mut h = None;
    while let Ok(x) = FindWindowExW(None, h, w!("Shell_SecondaryTrayWnd"), None) {
        if x.is_invalid() { break; }
        v.push(x);
        h = Some(x);
    }
    v
}
unsafe fn etat() -> u32 {
    let mut a = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, ..Default::default() };
    SHAppBarMessage(ABM_GETSTATE, &mut a) as u32
}
unsafe fn fixe_etat(h: HWND, e: u32) {
    let mut a = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, hWnd: h, lParam: LPARAM(e as isize), ..Default::default() };
    SHAppBarMessage(ABM_SETSTATE, &mut a);
}
/// À appeler avant de créer notre propre zone de notification.
pub unsafe fn masque() {
    let Some(h) = vraie_barre() else { journal("barre Windows introuvable"); return };
    // le témoin garde le réglage d'origine : on ne l'écrase pas après un arrêt brutal
    if !temoin().exists() { let _ = std::fs::write(temoin(), etat().to_string()); }
    fixe_etat(h, ABS_AUTOHIDE);
    recache();
}
pub unsafe fn recache() {
    for h in vraie_barre().into_iter().chain(secondaires()) {
        if IsWindowVisible(h).as_bool() { let _ = ShowWindowAsync(h, SW_HIDE); }
    }
}
/// Attend en répondant aux messages envoyés, sans en distribuer d'autres : le gardien voit que nous vivons encore.
unsafe fn patiente(ms: u32) {
    MsgWaitForMultipleObjects(None, false, ms, QS_SENDMESSAGE);
    let _ = PeekMessageW(&mut MSG::default(), None, 0, 0, PM_NOREMOVE | PM_QS_SENDMESSAGE);
}
/// Sans effet si la barre de Windows n'a pas été masquée par nous.
pub unsafe fn rend(attendre: bool) {
    let Ok(s) = std::fs::read_to_string(temoin()) else { return };
    // Explorer peut être en train de redémarrer : on l'attend un peu
    let (mut h, debut) = (vraie_barre(), Instant::now());
    while attendre && h.is_none() && debut.elapsed().as_secs() < 10 { patiente(250); h = vraie_barre(); }
    let Some(h) = h else { journal("barre Windows absente, rien à rendre"); return };
    fixe_etat(h, s.trim().parse().unwrap_or(0));
    let _ = ShowWindow(h, SW_SHOWNA);
    for x in secondaires() { let _ = ShowWindow(x, SW_SHOWNA); }
    let _ = std::fs::remove_file(temoin());
}
/// Après un plantage, Îlots revient tout seul : deux fois au plus en dix minutes.
fn relance() {
    let p = dossier().join("relances.txt");
    let ici = crate::socle::formats::epoch();
    let mut l: Vec<i64> = std::fs::read_to_string(&p).unwrap_or_default().lines().filter_map(|x| x.parse().ok()).filter(|t| ici - t < 600).collect();
    if l.len() >= 2 { journal("trop de plantages rapprochés : Îlots ne se relance pas"); return; }
    l.push(ici);
    let _ = std::fs::write(&p, l.iter().map(|t| t.to_string()).collect::<Vec<_>>().join("\n"));
    std::thread::sleep(Duration::from_secs(2));
    journal("Îlots se relance");
    if let Ok(e) = std::env::current_exe() { let _ = std::process::Command::new(e).arg("--relance").spawn(); }
}
/// Lance le gardien et rend sa poignée.
pub unsafe fn lance_gardien() -> Option<HANDLE> {
    let exe = std::env::current_exe().ok()?;
    enfant(&format!("\"{}\" --gardien {}", exe.display(), GetCurrentProcessId()), CREATE_NO_WINDOW).ok().map(|p| p.0)
}
/// Boucle du gardien : un second processus, minuscule, qui ne fait qu'attendre.
pub unsafe fn gardien(pid: u32) {
    let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, pid) else { rend(true); return };
    let mut bloque = 0;
    loop {
        if WaitForSingleObject(p, 2000) == WAIT_OBJECT_0 { break; }
        if let Ok(h) = FindWindowW(CLASSE_BARRE, None) {
            let mut r = 0;
            let ok = SendMessageTimeoutW(h, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 3000, Some(&mut r)).0 != 0;
            bloque = if ok { 0 } else { bloque + 1 };
            if bloque >= 3 {
                journal("la barre ne répond plus : arrêt forcé");
                let _ = TerminateProcess(p, 3);
                WaitForSingleObject(p, 5000);
                break;
            }
        }
    }
    let plante = temoin().exists();
    if plante { journal("la barre s'est arrêtée sans prévenir : retour de la barre Windows"); }
    rend(true);
    if plante && std::env::var_os("ILOTS_DOSSIER").is_none() { relance(); }
}
