//! Programmes en cours, lancements et alimentation.
use crate::socle::{fichiers::*, formats::*};
use std::collections::HashMap;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

pub unsafe fn chemin_exe(pid: u32) -> Option<String> {
    let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
    let mut b = [0u16; 1024];
    let mut n = b.len() as u32;
    let r = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
    let _ = CloseHandle(p);
    r.ok()?;
    Some(String::from_utf16_lossy(&b[..n as usize]))
}
pub type Procs = Vec<(u32, String, u64, u64)>;
#[link(name = "ntdll")]
unsafe extern "system" { fn NtQuerySystemInformation(c: u32, b: *mut u8, n: u32, r: *mut u32) -> i32; }
/// Processus : (pid, nom, temps processeur, mémoire privée active).
pub unsafe fn processus() -> Vec<(u32, String, u64, u64)> {
    let mut b = vec![0u64; 1 << 17];
    loop {
        let mut r = 0;
        let s = NtQuerySystemInformation(5, b.as_mut_ptr() as _, (b.len() * 8) as u32, &mut r);
        if s as u32 == 0xC0000004 && b.len() < 1 << 24 { b = vec![0u64; b.len() * 2]; continue; }
        if s < 0 { return vec![]; }
        break;
    }
    let base = b.as_ptr() as *const u8;
    let mut o = 0usize;
    let mut v = vec![];
    // disposition 64 bits de SYSTEM_PROCESS_INFORMATION
    loop {
        let p = base.add(o);
        let suiv = *(p as *const u32) as usize;
        let prive = *(p.add(8) as *const i64) as u64;
        let temps = (*(p.add(40) as *const i64) + *(p.add(48) as *const i64)) as u64;
        let lg = *(p.add(56) as *const u16) as usize / 2;
        let nom = *(p.add(64) as *const *const u16);
        let pid = *(p.add(80) as *const u64) as u32;
        let ws = *(p.add(144) as *const u64);
        if pid != 0 && !nom.is_null() {
            let n = String::from_utf16_lossy(std::slice::from_raw_parts(nom, lg));
            v.push((pid, n, temps, if prive > 0 { prive } else { ws }));
        }
        if suiv == 0 { break; }
        o += suiv;
    }
    v
}
/// Lance hors du fil d'affichage : un lancement lent ne fige jamais la barre.
pub fn lance(cible: String, args: String) {
    std::thread::spawn(move || unsafe {
        use windows::Win32::System::Com::*;
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let r = ShellExecuteW(None, None, &hs(&cible), &hs(&args), None, SW_SHOWNORMAL);
        if r.0 as isize <= 32 { journal(&format!("lancement impossible ({}) : {cible}", r.0 as isize)); }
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
/// Le bouton principal de la souris, même pour un gaucher qui a inversé les boutons.
pub fn clic_gauche() -> i32 { if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { 2 } else { 1 } }
/// État de l'alimentation. `reste_s` : autonomie annoncée par Windows. `economie` : mode économie d'énergie.
pub struct Alimentation { pub secteur: bool, pub batterie: bool, pub pct: u8, pub reste_s: Option<i64>, pub economie: bool }
pub fn alimentation() -> Option<Alimentation> {
    use windows::Win32::System::Power::*;
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
    Some(Alimentation {
        secteur: s.ACLineStatus != 0, batterie: s.BatteryFlag & 128 == 0 && s.BatteryFlag != 255 && s.BatteryLifePercent <= 100, pct: s.BatteryLifePercent,
        reste_s: (s.BatteryLifeTime != u32::MAX).then_some(s.BatteryLifeTime as i64), economie: s.SystemStatusFlag == 1,
    })
}
/// Portable débranché.
pub fn sur_pile() -> bool { alimentation().is_some_and(|a| !a.secteur) }
/// Processus parent, et nom sans extension en minuscules.
pub unsafe fn parents() -> HashMap<u32, (u32, String)> {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    let mut o = HashMap::new();
    let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return o };
    let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut ok = Process32FirstW(s, &mut e).is_ok();
    while ok { o.insert(e.th32ProcessID, (e.th32ParentProcessID, radical(&wz(&e.szExeFile)).to_lowercase())); ok = Process32NextW(s, &mut e).is_ok(); }
    let _ = CloseHandle(s);
    o
}
/// Chemin des programmes de cette session Windows.
pub unsafe fn de_ma_session(l: &Procs) -> HashMap<u32, String> {
    use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    let session = |p: u32| { let mut s = 0; ProcessIdToSessionId(p, &mut s).ok().map(|_| s) };
    let moi = session(GetCurrentProcessId());
    l.iter().filter(|p| session(p.0).is_some_and(|s| Some(s) == moi)).filter_map(|p| chemin_exe(p.0).map(|c| (p.0, c))).collect()
}
/// Lance un processus par sa ligne de commande : sa poignée et son numéro.
pub unsafe fn enfant(ligne: &str, drapeaux: PROCESS_CREATION_FLAGS) -> Result<(HANDLE, u32)> {
    let mut c: Vec<u16> = ligne.encode_utf16().chain([0]).collect();
    let s = STARTUPINFOW { cb: std::mem::size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    let mut p = PROCESS_INFORMATION::default();
    CreateProcessW(None, Some(PWSTR(c.as_mut_ptr())), None, None, false, drapeaux, None, None, &s, &mut p)?;
    let _ = CloseHandle(p.hThread);
    Ok((p.hProcess, p.dwProcessId))
}
/// Joue un son de Windows (dossier Media), sans attendre la fin.
pub unsafe fn joue_son(nom: &str, defaut: bool) {
    use windows::Win32::Media::Audio::*;
    let _ = PlaySoundW(&hs(&format!("{}\\Media\\{nom}", windir())), None, SND_FILENAME | SND_ASYNC | if defaut { SND_FLAGS(0) } else { SND_NODEFAULT });
}
pub unsafe fn tais_son() { use windows::Win32::Media::Audio::*; let _ = PlaySoundW(None, None, SND_ASYNC); }
