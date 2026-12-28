//! Ménage de l'arrière-plan : applis de la session, sans fenêtre, qu'on peut fermer sans danger.
use crate::applis::{fenetre_visible, toutes};
use crate::config::journal;
use std::collections::{BTreeMap, HashMap, HashSet};
use windows::Win32::Foundation::*;
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

#[derive(Clone, Debug)]
pub struct Ligne { pub cle: String, pub nom: String, pub pids: Vec<u32>, pub mem: u64, pub coche: bool }

/// Cochées d'office : assistants de mise à jour et compagnons que Windows ou l'éditeur relance au besoin.
const INUTILES: &[(&str, &str)] = &[
    ("msedge", "Microsoft Edge (arrière-plan)"), ("microsoftedgeupdate", "Mise à jour d'Edge"),
    ("googleupdate", "Mise à jour de Google"), ("googlecrashhandler", "Rapports de Google"), ("googlecrashhandler64", "Rapports de Google (64 bits)"),
    ("adobearm", "Mise à jour d'Adobe"), ("adobecollabsync", "Synchronisation d'Acrobat"), ("ccxprocess", "Adobe CCX"), ("adobeipcbroker", "Adobe IPC Broker"), ("adobenotificationclient", "Notifications d'Adobe"), ("acrotray", "Acrobat Tray"),
    ("jusched", "Mise à jour de Java"), ("jucheck", "Vérification de Java"),
    ("phoneexperiencehost", "Mobile connecté"), ("yourphone", "Mobile connecté"), ("crossdeviceservice", "Appareils connectés"), ("crossdeviceresume", "Reprise entre appareils"),
    ("widgets", "Widgets de Windows"), ("widgetservice", "Service des widgets"),
    ("gamebar", "Barre de jeu Xbox"), ("gamebarftserver", "Barre de jeu Xbox (service)"), ("xboxpcappft", "Appli Xbox (service)"), ("xboxpcapp", "Appli Xbox"),
    ("copilot", "Copilot"), ("m365copilot", "Microsoft 365 Copilot"), ("skype", "Skype"), ("cortana", "Cortana"), ("ituneshelper", "Assistant iTunes"),
    ("browser_assistant", "Assistant Opera"), ("opera_autoupdate", "Mise à jour d'Opera"),
];
/// Jamais proposées : barre, fond d'écran, pilotes, sécurité, périphériques, terminaux et outils de travail.
const PROTEGEES: &[&str] = &[
    "ilots", "rs-", "winrust", "claude", "node", "windhawk", "powertoys", "autohotkey", "rainmeter", "translucenttb",
    "wallpaper", "webwallpaper", "ui32", "msedgewebview2", "securityhealth", "vgtray", "vgc", "msmpeng", "easyanticheat", "beservice",
    "rtk", "realtek", "nahimic", "dolby", "waves", "maxx", "nvcontainer", "nvidia", "nvdisplay", "nvsphelper", "radeon", "amd", "cncmd", "atie", "igfx", "igcc", "intel", "mcafee", "uihost", "mc-", "norton", "avast", "avg", "tabtip", "bun", "vpnui", "csc_ui", "dirac", "aula", "atk",
    "lghub", "logi", "razer", "rz", "corsair", "icue", "steelseries", "asus", "armoury", "msi", "lenovo", "dell", "hp", "acer", "synaptics", "syntp", "etd", "elan", "fancontrol",
    "1password", "bitwarden", "keepass", "protonvpn", "nordvpn", "expressvpn", "tailscale", "wireguard", "openvpn", "obs",
    "powershell", "pwsh", "cmd", "conhost", "openconsole", "windowsterminal", "bash", "wsl", "python", "cargo", "git", "ssh", "docker", "com.docker", "ollama", "postgres", "mysql", "java",
    "nvda", "jfw", "explorer", "ctfmon", "textinputhost", "startmenuexperiencehost", "shellexperiencehost", "searchhost", "runtimebroker", "applicationframehost", "systemsettings", "lockapp", "winstore.app", "taskmgr", "rtaskmgr",
];

fn radical(exe: &str) -> String { exe.rsplit(['\\', '/']).next().unwrap_or(exe).to_lowercase().trim_end_matches(".exe").to_string() }

/// Programmes qui ont au moins une fenêtre à l'écran ou réduite : on n'y touche pas.
unsafe fn avec_fenetre(chemins: &HashMap<u32, String>) -> HashSet<String> {
    toutes().into_iter().filter(|h| fenetre_visible(*h)).filter_map(|h| {
        let mut p = 0;
        GetWindowThreadProcessId(h, Some(&mut p));
        chemins.get(&p).map(|c| radical(c))
    }).collect()
}

pub unsafe fn liste(choix: &BTreeMap<String, bool>) -> Vec<Ligne> {
    let mut moi = 0;
    let _ = ProcessIdToSessionId(GetCurrentProcessId(), &mut moi);
    let win = std::env::var("WINDIR").unwrap_or("C:\\Windows".into()).to_lowercase() + "\\";
    let procs = crate::perf::processus();
    let chemins: HashMap<u32, String> = procs.iter().filter_map(|p| {
        let mut s = 0;
        if ProcessIdToSessionId(p.0, &mut s).is_err() || s != moi { return None; }
        crate::windows_bar::nom_exe(p.0).map(|c| (p.0, c))
    }).collect();
    let visibles = avec_fenetre(&chemins);
    let mut m: BTreeMap<String, Ligne> = BTreeMap::new();
    for (pid, _, _, mem) in &procs {
        let Some(c) = chemins.get(pid) else { continue };
        let cle = radical(c);
        if *pid == GetCurrentProcessId() || c.to_lowercase().starts_with(&win) || visibles.contains(&cle) || PROTEGEES.iter().any(|p| cle.starts_with(p)) { continue; }
        let connu = INUTILES.iter().find(|i| i.0 == cle);
        let l = m.entry(cle.clone()).or_insert_with(|| Ligne {
            nom: connu.map(|i| i.1.to_string()).unwrap_or_else(|| crate::applis::description(c).unwrap_or_else(|| cle.clone())),
            coche: choix.get(&cle).copied().unwrap_or(connu.is_some()), cle, pids: vec![], mem: 0,
        });
        l.pids.push(*pid); l.mem += mem;
    }
    // les miettes inconnues n'apportent rien : on ne propose que ce qui pèse
    let mut v: Vec<Ligne> = m.into_values().filter(|l| l.coche || l.mem >= 10 << 20 || choix.contains_key(&l.cle)).collect();
    for l in &mut v { l.nom = l.nom.replace("&apos;", "'").replace("&amp;", "&"); }
    v.sort_by(|a, b| b.coche.cmp(&a.coche).then(b.mem.cmp(&a.mem)));
    v
}

/// Travail fait en arrière-plan : la barre ne se fige pas pendant la lecture des programmes.
pub enum Rendu { Liste(Vec<Ligne>), Bilan(Vec<Ligne>, usize, u64, usize) }
static RENDU: std::sync::Mutex<Option<Rendu>> = std::sync::Mutex::new(None);
pub fn rendu() -> Option<Rendu> { RENDU.lock().unwrap().take() }
fn au_fond(f: impl FnOnce() -> Rendu + Send + 'static, fini: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED); }
        let r = f();
        *RENDU.lock().unwrap() = Some(r);
        fini();
    });
}
pub fn demande_liste(choix: BTreeMap<String, bool>, fini: impl Fn() + Send + 'static) { au_fond(move || Rendu::Liste(unsafe { liste(&choix) }), fini); }
pub fn demande_fermeture(l: Vec<Ligne>, fini: impl Fn() + Send + 'static) { au_fond(move || { let (n, m, r) = unsafe { ferme(&l) }; Rendu::Bilan(l, n, m, r) }, fini); }

/// Ferme les applis cochées. Rend (applis fermées, mémoire rendue, refus).
pub unsafe fn ferme(l: &[Ligne]) -> (usize, u64, usize) {
    let (mut n, mut mem, mut refus) = (0, 0, 0);
    // la liste a pu vieillir : une appli rouverte entre-temps garde ses fenêtres
    let chemins: HashMap<u32, String> = crate::perf::processus().iter().filter_map(|p| crate::windows_bar::nom_exe(p.0).map(|c| (p.0, c))).collect();
    let visibles = avec_fenetre(&chemins);
    for a in l.iter().filter(|a| a.coche && !visibles.contains(&a.cle)) {
        let mut ok = false;
        let mut non = false;
        for (pid, c) in chemins.iter().filter(|x| a.pids.contains(x.0)) {
            if radical(c) != a.cle { continue; }
            match OpenProcess(PROCESS_TERMINATE, false, *pid) {
                Ok(p) => { if TerminateProcess(p, 0).is_ok() { ok = true; } else { non = true; } let _ = CloseHandle(p); }
                Err(_) => non = true,
            }
        }
        // les processus enfants disparaissent souvent avec le premier : un seul succès suffit
        if ok { n += 1; mem += a.mem; journal(&format!("ménage : {} fermé", a.cle)); } else if non { refus += 1; }
    }
    (n, mem, refus)
}

/// Programmes partagés par tout Windows : on ferme leurs fenêtres, jamais eux.
const COMMUNS: &[&str] = &["explorer", "applicationframehost", "dllhost", "rundll32", "svchost", "ilots", "mmc", "cmd", "conhost", "openconsole"];

/// Processus à arrêter pour quitter une appli : ceux de ses fenêtres, ou tous les siens si elle n'en a pas.
pub unsafe fn cibles(a: &crate::applis::Appli) -> Vec<(u32, String)> {
    let mut v: Vec<(u32, String)> = vec![];
    for f in &a.fens {
        let mut p = 0;
        GetWindowThreadProcessId(crate::applis::hw(f.h), Some(&mut p));
        if let Some(c) = crate::windows_bar::nom_exe(p) { v.push((p, c)); }
    }
    let store = v.is_empty() || v.iter().any(|x| radical(&x.1) == "applicationframehost");
    if let Some(e) = a.epingle.as_ref().filter(|_| store) {
        let mut moi = 0;
        let _ = ProcessIdToSessionId(GetCurrentProcessId(), &mut moi);
        for p in crate::perf::processus() {
            let mut s = 0;
            if ProcessIdToSessionId(p.0, &mut s).is_err() || s != moi { continue; }
            let Some(c) = crate::windows_bar::nom_exe(p.0) else { continue };
            let sien = if e.exe.contains('\\') { e.exe.eq_ignore_ascii_case(&c) } else { !e.exe.is_empty() && radical(&e.exe) == radical(&c) };
            if (sien && a.fens.is_empty()) || crate::applis::paquet_tourne(e, &[c.clone()]) { v.push((p.0, c)); }
        }
    }
    v.retain(|x| !COMMUNS.contains(&radical(&x.1).as_str()));
    v.sort(); v.dedup();
    v
}
/// Attend que l'appli s'arrête d'elle-même, puis arrête ce qui reste en arrière-plan.
/// Une fenêtre encore là (question « Enregistrer ? ») annule tout.
pub unsafe fn acheve(cibles: Vec<(u32, String)>, avait_fenetre: bool) {
    let vit = |c: &(u32, String)| crate::windows_bar::nom_exe(c.0).as_deref() == Some(c.1.as_str());
    let montre = || toutes().into_iter().filter(|h| fenetre_visible(*h)).any(|h| { let mut p = 0; GetWindowThreadProcessId(h, Some(&mut p)); cibles.iter().any(|c| c.0 == p) });
    if avait_fenetre {
        for _ in 0..16 { std::thread::sleep(std::time::Duration::from_millis(250)); if !cibles.iter().any(vit) { return; } }
    }
    if montre() { return; }
    for c in cibles.iter().filter(|c| vit(c)) {
        if let Ok(p) = OpenProcess(PROCESS_TERMINATE, false, c.0) { let _ = TerminateProcess(p, 0); let _ = CloseHandle(p); journal(&format!("quitté : {}", radical(&c.1))); }
    }
}
