//! Relevé des activités en direct : son de chaque appli, micro, caméra et téléchargements.
//! Tout se passe sur ce PC, et seulement pendant qu'un aperçu est ouvert.
use super::VEILLE;
use crate::socle::formats::*;
use crate::systeme::processus::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::core::*;

/// Son d'un programme dans le mélangeur de Windows.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Son { pub niveau: f32, pub vol: f32, pub muet: bool, pub entendu: bool }
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Telecharge { pub nom: String, pub octets: u64, pub debit: f64, pub famille: u8 }
#[derive(Default)]
pub struct Etat {
    pub sons: HashMap<String, Son>, mixeur: Vec<(String, Son)>, pub micro: Vec<(String, i64)>, pub camera: Vec<(String, i64)>,
    pub tel: Vec<Telecharge>
}
/// Applis qui ont un son ouvert, pour le menu du volume.
pub fn mixeur() -> Vec<(String, Son)> { etat().mixeur.clone() }
pub enum Reglage { Volume(f32), Muet }
static ETAT: OnceLock<Mutex<Etat>> = OnceLock::new();
static ORDRES: Mutex<Vec<(String, Reglage)>> = Mutex::new(vec![]);
static FIL: OnceLock<std::thread::Thread> = OnceLock::new();
pub fn etat() -> std::sync::MutexGuard<'static, Etat> { ETAT.get_or_init(Default::default).lock().unwrap() }
pub fn actif() -> bool { VEILLE.apercu.load(SeqCst) }
/// Un aperçu s'ouvre ou se ferme.
pub fn regarde(on: bool) {
    if VEILLE.apercu.swap(on, SeqCst) == on || !on { return; }
    if let Some(f) = FIL.get() { f.unpark(); }
}
pub fn regle(cle: String, r: Reglage) {
    // l'affichage suit tout de suite, sans attendre Windows
    let mut e = etat();
    let e = &mut *e;
    for s in e.sons.get_mut(&cle).into_iter().chain(e.mixeur.iter_mut().filter(|m| m.0 == cle).map(|m| &mut m.1)) {
        match r { Reglage::Volume(v) => { s.vol = v; s.muet = false; } Reglage::Muet => s.muet = !s.muet }
    }
    ORDRES.lock().unwrap().push((cle, r));
    if let Some(f) = FIL.get() { f.unpark(); }
}
struct Session { cles: Vec<String>, c: IAudioSessionControl2, v: ISimpleAudioVolume, m: IAudioMeterInformation }
pub fn demarre(reveil: impl Fn() + Send + 'static) {
    let t = std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let mut l: Vec<Session> = vec![];
        let mut entendus: HashMap<String, Instant> = HashMap::new();
        let mut poids: HashMap<std::path::PathBuf, (u64, Instant, f64)> = HashMap::new();
        let mut n = 0u32;
        let mut procs: HashMap<u32, (u32, String)> = HashMap::new();
        loop {
            // avant de regarder si l'aperçu est fermé : le dernier réglage s'applique même s'il vient de l'être
            applique(&l, std::mem::take(&mut *ORDRES.lock().unwrap()));
            if !actif() {
                l.clear();
                entendus.clear();
                poids.clear();
                procs.clear();
                n = 0;
                { let mut e = etat(); e.sons.clear(); e.mixeur.clear(); e.tel.clear(); }
                std::thread::park();
                continue;
            }
            if n % 12 == 0 {
                // le registre d'abord : c'est immédiat, et l'appel en cours est ce qui compte le plus
                let (mi, ca) = (en_usage("microphone"), en_usage("webcam"));
                { let mut e = etat(); e.micro = mi; e.camera = ca; }
                l = sessions(&mut procs).unwrap_or_default();
            }
            if n % 6 == 0 { let t = telechargements(&mut poids); etat().tel = t; }
            let mut sons: HashMap<String, Son> = HashMap::new();
            for s in &l {
                if s.c.GetState().map(|e| e != AudioSessionStateActive).unwrap_or(true) { continue; }
                let p = s.m.GetPeakValue().unwrap_or(0.0);
                for c in &s.cles {
                    if p > 0.0008 { entendus.insert(c.clone(), Instant::now()); }
                    let q = sons.entry(c.clone()).or_insert(Son {
                        vol: s.v.GetMasterVolume().unwrap_or(1.0), muet: s.v.GetMute().map(|m| m.as_bool()).unwrap_or(false), ..Default::default()
                    });
                    q.niveau = q.niveau.max(p);
                    q.entendu = q.muet || entendus.get(c).map(|t| t.elapsed().as_secs() < 4).unwrap_or(false);
                }
            }
            // un programme par ligne, dans un ordre qui ne bouge pas
            let mut mix: Vec<(String, Son)> = l.iter()
                .filter_map(|s| s.cles.iter().find(|c| s.cles.len() == 1 || !c.contains("webview") && !c.contains("helper")).or(s.cles.first()))
                .filter_map(|c| sons.get(c).map(|s| (c.clone(), *s))).collect();
            mix.sort_by(|a, b| a.0.cmp(&b.0)); mix.dedup_by(|a, b| a.0 == b.0); mix.truncate(6);
            { let mut e = etat(); e.sons = sons; e.mixeur = mix; }
            // le premier relevé s'affiche tout de suite, sans attendre le prochain rafraîchissement
            if n == 1 { reveil(); }
            n += 1;
            std::thread::park_timeout(Duration::from_millis(80));
        }
    });
    let _ = FIL.set(t.thread().clone());
}
unsafe fn applique(l: &[Session], ordres: Vec<(String, Reglage)>) {
    for (cle, r) in ordres {
        let coupe = l.iter().filter(|s| s.cles.contains(&cle)).any(|s| s.v.GetMute().map(|m| m.as_bool()).unwrap_or(false));
        for s in l.iter().filter(|s| s.cles.contains(&cle)) {
            let _ = match r {
                Reglage::Volume(v) => s.v.SetMasterVolume(v.clamp(0.0, 1.0), std::ptr::null()).and_then(|_| s.v.SetMute(false, std::ptr::null())),
                Reglage::Muet => s.v.SetMute(!coupe, std::ptr::null()),
            };
        }
    }
}
/// Sons en cours, rattachés au programme et à ceux qui l'ont lancé : le son d'une page vient souvent d'un processus annexe.
unsafe fn sessions(procs: &mut HashMap<u32, (u32, String)>) -> Result<Vec<Session>> {
    let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let g: IAudioSessionManager2 = e.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
    let l = g.GetSessionEnumerator()?;
    let mut v = vec![];
    for i in 0..l.GetCount()? {
        let Ok(c) = l.GetSession(i).and_then(|c| c.cast::<IAudioSessionControl2>()) else { continue };
        let mut p = c.GetProcessId().unwrap_or(0);
        if p == 0 { continue; }
        if !procs.contains_key(&p) { *procs = parents(); }
        let mut cles: Vec<String> = vec![];
        for _ in 0..4 {
            let Some((parent, nom)) = procs.get(&p) else { break };
            if matches!(nom.as_str(), "explorer" | "svchost" | "services" | "cmd" | "powershell" | "sihost" | "winlogon") { break; }
            if !cles.contains(nom) { cles.push(nom.clone()); }
            p = *parent;
        }
        if cles.is_empty() { continue; }
        let (Ok(vo), Ok(m)) = (c.cast(), c.cast()) else { continue };
        v.push(Session { cles, c, v: vo, m });
    }
    Ok(v)
}
/// Programmes qui utilisent le micro ou la caméra, et depuis quand, d'après le registre de confidentialité de Windows.
pub unsafe fn en_usage(quoi: &str) -> Vec<(String, i64)> {
    unsafe fn cherche(k: HKEY, fond: bool, o: &mut Vec<(String, i64)>) {
        for i in 0..400 {
            let mut n = [0u16; 512];
            let mut l = n.len() as u32;
            if RegEnumKeyExW(k, i, Some(PWSTR(n.as_mut_ptr())), &mut l, None, None, None, None).is_err() { return; }
            let mut s = HKEY::default();
            if RegOpenKeyExW(k, PCWSTR(n.as_ptr()), None, KEY_READ, &mut s).is_err() { continue; }
            let nom = wz(&n);
            if fond && nom == "NonPackaged" { cherche(s, false, o); } else {
                let lit = |v: PCWSTR| {
                    let (mut x, mut t) = (0u64, 8u32);
                    RegQueryValueExW(s, v, None, None, Some(&mut x as *mut _ as *mut u8), Some(&mut t)).is_ok().then_some(x)
                };
                let d = lit(w!("LastUsedTimeStart")).unwrap_or(0);
                if d != 0 && lit(w!("LastUsedTimeStop")) == Some(0) {
                    o.push((if fond { nom.to_lowercase() } else { radical(&nom.replace('#', "\\")).to_lowercase() }, unix_de_windows(d)));
                }
            }
            let _ = RegCloseKey(s);
        }
    }
    let mut o = vec![];
    let mut k = HKEY::default();
    if RegOpenKeyExW(
        HKEY_CURRENT_USER, &hs(&format!("Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\{quoi}")), None,
        KEY_READ, &mut k
    ).is_ok() { cherche(k, true, &mut o); let _ = RegCloseKey(k); }
    o
}
/// 1 Chromium, 2 Firefox, 3 Opera, 0 autre.
/// Windows signale les changements du registre de confidentialité : sans signal, rien à relire.
pub unsafe fn usage_change() -> bool {
    use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
    thread_local! { static VEILLE: std::cell::Cell<Option<(isize, isize)>> = const { std::cell::Cell::new(None) }; }
    let arme = |k: HKEY, e: HANDLE| RegNotifyChangeKeyValue(k, true, REG_NOTIFY_CHANGE_LAST_SET | REG_NOTIFY_CHANGE_NAME, Some(e), true).is_ok();
    match VEILLE.get() {
        Some((k, e)) => {
            let (k, e) = (HKEY(k as *mut _), HANDLE(e as *mut _));
            if WaitForSingleObject(e, 0) != WAIT_OBJECT_0 { return false; }
            arme(k, e);
            true
        }
        None => {
            let mut k = HKEY::default();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore"), None,
                KEY_READ | KEY_NOTIFY, &mut k
            ).is_err() { return true; }
            match CreateEventW(None, false, false, None) {
                Ok(e) if arme(k, e) => VEILLE.set(Some((k.0 as isize, e.0 as isize))),
                _ => { let _ = RegCloseKey(k); }
            }
            true
        }
    }
}
pub fn famille(exe: &str) -> u8 {
    match exe {
        "chrome" | "msedge" | "brave" | "vivaldi" | "thorium" | "arc" | "chromium" => 1,
        "firefox" | "zen" | "librewolf" | "waterfox" | "floorp" => 2,
        "opera" => 3,
        _ => 0
    }
}
/// Fichiers que les navigateurs sont en train d'écrire dans Téléchargements.
fn telechargements(poids: &mut HashMap<std::path::PathBuf, (u64, Instant, f64)>) -> Vec<Telecharge> {
    let mut o = vec![];
    let Some(d) = std::env::var_os("ILOTS_TELECHARGEMENTS").map(Into::into).or_else(crate::socle::fichiers::telechargements) else { return o };
    let Ok(l) = std::fs::read_dir(&d) else { return o };
    for f in l.flatten() {
        let p = f.path();
        let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let fam = match ext.as_str() { "crdownload" => 1, "part" => 2, "opdownload" => 3, _ => continue };
        // le dossier garde une taille ancienne tant que le fichier est ouvert : on demande au fichier lui-même
        let Ok(m) = std::fs::File::open(&p).and_then(|f| f.metadata()).or_else(|_| f.metadata()) else { continue };
        let n = m.len();
        let vieux = m.modified().ok().and_then(|t| t.elapsed().ok()).map(|t| t.as_secs() > 15).unwrap_or(false);
        let e = poids.entry(p.clone()).or_insert((n, Instant::now(), 0.0));
        let dt = e.1.elapsed().as_secs_f64();
        if dt > 0.8 { let v = n.saturating_sub(e.0) as f64 / dt; e.2 = if e.2 > 0.0 { e.2 * 0.6 + v * 0.4 } else { v }; e.0 = n; e.1 = Instant::now(); }
        if vieux && e.2 < 1.0 { continue; } // reste d'un téléchargement abandonné
        let b = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let bas = b.to_lowercase();
        let nom = if bas.starts_with("non confirm") || bas.starts_with("unconfirmed") { String::new() } else if fam == 2 {
            // « AbC12xyz.zip.part » accompagne un « film.zip » encore vide
            let x = b.rsplit_once('.').map(|x| x.1.to_lowercase()).unwrap_or_default();
            std::fs::read_dir(&d).ok().into_iter().flatten().flatten()
                .filter(|g| g.path().extension().map(|e| e.to_string_lossy().to_lowercase() == x).unwrap_or(false) && g.metadata().map(|m| m.len() == 0).unwrap_or(false))
                .map(|g| g.file_name().to_string_lossy().to_string()).next().unwrap_or(b)
        } else { b };
        o.push(Telecharge { nom, octets: n, debit: e.2, famille: fam });
    }
    o.sort_by_key(|t| std::cmp::Reverse(t.debit as u64));
    o
}
/// « 37 % Extraction de photos.zip » : l'avancement écrit dans le titre, comme le font la copie de fichiers et 7-Zip.
pub fn avancement_lu(t: &str, exe: &str) -> Option<(f32, String)> {
    let i = t.find('%')?;
    // « Budget 20 % » ou « 100% Orange Juice » ne sont pas des avancements : le nombre ouvre le titre, sauf chez ceux qu'on connaît
    let connu = [
        "explorer", "7z", "winrar", "handbrake", "nanazip", "peazip", "bandizip", "setup", "install", "ffmpeg", "windowsterminal"
    ].iter().any(|k| exe.contains(k));
    let av = t[..i].trim_end_matches([' ', '\u{a0}', '\u{202f}']);
    let d = av.rfind(|c: char| !(c.is_ascii_digit() || c == ',' || c == '.')).map(|k| k + av[k..].chars().next().unwrap().len_utf8()).unwrap_or(0);
    let v: f32 = av[d..].replace(',', ".").parse().ok()?;
    if !(0.0..=100.0).contains(&v) || (!connu && (d > 1 || v >= 100.0)) { return None; }
    let reste = format!("{} {}", av[..d].trim(), t[i + 1..].trim());
    let reste = reste.trim_matches(|c: char| " -–—:|·()[]".contains(c)).to_string();
    let mut l = reste.chars();
    Some((v, l.next().map(|c| c.to_uppercase().chain(l).collect()).unwrap_or_default()))
}
static ESSAI: AtomicBool = AtomicBool::new(false);
pub fn essai() -> bool { ESSAI.load(SeqCst) }
/// Niveau du son d'un programme, s'il en émet.
pub fn niveau(cle: &str) -> Option<f32> { etat().sons.get(cle).filter(|s| s.entendu).map(|s| if s.muet { 0.0 } else { s.niveau }) }
/// Données factices pour les essais de rendu.
pub fn impose(son: &str, appel: &str, tel: u8) {
    ESSAI.store(true, SeqCst);
    let mut e = etat();
    e.sons.insert(son.into(), Son { niveau: 0.35, vol: 0.7, muet: false, entendu: true });
    e.mixeur = vec![
        (son.into(), Son { niveau: 0.35, vol: 0.7, muet: false, entendu: true }),
        ("spotify".into(), Son { niveau: 0.2, vol: 0.45, muet: false, entendu: true })
    ];
    e.micro = vec![(appel.into(), epoch() - 754)];
    e.camera = e.micro.clone();
    e.tel = vec![Telecharge { nom: "ubuntu-26.04-desktop.iso".into(), octets: 2_340_000_000, debit: 24.3e6, famille: tel }];
}
#[cfg(test)]
mod tests { #[test] fn titres() {
    assert_eq!(super::avancement_lu("45% terminé", "x"), Some((45.0, "Terminé".into())));
    assert_eq!(super::avancement_lu("Extraction 7,5 % - a.zip", "7zg"), Some((7.5, "Extraction - a.zip".into())));
    assert_eq!(super::avancement_lu("Budget 20 %", "excel"), None);
    assert_eq!(super::avancement_lu("100% Orange Juice", "x"), None);
    assert_eq!(super::avancement_lu("Promo % folle", "7z"), None);
} }
