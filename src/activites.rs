//! Activités en direct : ce que fait chaque appli en ce moment, montré dans les aperçus de la barre et d'Alt+Tab.
//! Tout est relevé sur place, et seulement pendant qu'un aperçu est ouvert.
use crate::applis::{radical, Appli, Fen};
use crate::gfx::*;
use crate::ile::{cloche, dessine_geste};
use crate::media::{self, Morceau};
use crate::notifs::Notif;
use crate::ui::*;
use crate::util::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Registry::*;

/// Son d'un programme dans le mélangeur de Windows.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Son { pub niveau: f32, pub vol: f32, pub muet: bool, pub entendu: bool }
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Telecharge { pub nom: String, pub octets: u64, pub debit: f64, famille: u8 }
#[derive(Default)]
pub struct Etat { sons: HashMap<String, Son>, mixeur: Vec<(String, Son)>, micro: Vec<(String, i64)>, camera: Vec<(String, i64)>, tel: Vec<Telecharge> }
#[derive(Clone)]
pub enum Act {
    /// Micro ou caméra utilisés, depuis cette date.
    Appel { micro: bool, camera: bool, depuis: i64 },
    Media(Morceau),
    Avance(f32, String),
    Tel(Telecharge),
    Notif(Notif, usize),
    Son(Son),
}
/// Applis qui ont un son ouvert, pour le menu du volume.
pub fn mixeur() -> Vec<(String, Son)> { etat().mixeur.clone() }
pub enum Reglage { Volume(f32), Muet }

static ETAT: OnceLock<Mutex<Etat>> = OnceLock::new();
static ORDRES: Mutex<Vec<(String, Reglage)>> = Mutex::new(vec![]);
static ACTIF: AtomicBool = AtomicBool::new(false);
static FIL: OnceLock<std::thread::Thread> = OnceLock::new();
fn etat() -> std::sync::MutexGuard<'static, Etat> { ETAT.get_or_init(Default::default).lock().unwrap() }
pub fn actif() -> bool { ACTIF.load(SeqCst) }
/// Un aperçu s'ouvre ou se ferme.
pub fn regarde(on: bool) {
    if ACTIF.swap(on, SeqCst) == on || !on { return; }
    if let Some(f) = FIL.get() { f.unpark(); }
}
pub fn regle(cle: String, r: Reglage) {
    // l'affichage suit tout de suite, sans attendre Windows
    let mut e = etat();
    let e = &mut *e;
    for s in e.sons.get_mut(&cle).into_iter().chain(e.mixeur.iter_mut().filter(|m| m.0 == cle).map(|m| &mut m.1)) { match r { Reglage::Volume(v) => { s.vol = v; s.muet = false; } Reglage::Muet => s.muet = !s.muet } }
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
            if !actif() { l.clear(); entendus.clear(); poids.clear(); procs.clear(); n = 0; { let mut e = etat(); e.sons.clear(); e.mixeur.clear(); e.tel.clear(); } std::thread::park(); continue; }
            if n % 12 == 0 {
                // le registre d'abord : c'est immédiat, et l'appel en cours est ce qui compte le plus
                let (mi, ca) = (en_usage("microphone"), en_usage("webcam"));
                { let mut e = etat(); e.micro = mi; e.camera = ca; }
                l = sessions(&mut procs).unwrap_or_default();
            }
            if n % 6 == 0 { let t = telechargements(&mut poids); etat().tel = t; }
            let ordres = std::mem::take(&mut *ORDRES.lock().unwrap());
            for (cle, r) in ordres {
                let coupe = l.iter().filter(|s| s.cles.contains(&cle)).any(|s| s.v.GetMute().map(|m| m.as_bool()).unwrap_or(false));
                for s in l.iter().filter(|s| s.cles.contains(&cle)) {
                    let _ = match r { Reglage::Volume(v) => s.v.SetMasterVolume(v.clamp(0.0, 1.0), std::ptr::null()).and_then(|_| s.v.SetMute(false, std::ptr::null())), Reglage::Muet => s.v.SetMute(!coupe, std::ptr::null()) };
                }
            }
            let mut sons: HashMap<String, Son> = HashMap::new();
            for s in &l {
                if s.c.GetState().map(|e| e != AudioSessionStateActive).unwrap_or(true) { continue; }
                let p = s.m.GetPeakValue().unwrap_or(0.0);
                for c in &s.cles {
                    if p > 0.0008 { entendus.insert(c.clone(), Instant::now()); }
                    let q = sons.entry(c.clone()).or_insert(Son { vol: s.v.GetMasterVolume().unwrap_or(1.0), muet: s.v.GetMute().map(|m| m.as_bool()).unwrap_or(false), ..Default::default() });
                    q.niveau = q.niveau.max(p);
                    q.entendu = q.muet || entendus.get(c).map(|t| t.elapsed().as_secs() < 4).unwrap_or(false);
                }
            }
            // un programme par ligne, dans un ordre qui ne bouge pas
            let mut mix: Vec<(String, Son)> = l.iter().filter_map(|s| s.cles.iter().find(|c| s.cles.len() == 1 || !c.contains("webview") && !c.contains("helper")).or(s.cles.first())).filter_map(|c| sons.get(c).map(|s| (c.clone(), *s))).collect();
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
        if !procs.contains_key(&p) { *procs = processus(); }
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
unsafe fn processus() -> HashMap<u32, (u32, String)> {
    let mut o = HashMap::new();
    let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return o };
    let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut ok = Process32FirstW(s, &mut e).is_ok();
    while ok { o.insert(e.th32ProcessID, (e.th32ParentProcessID, radical(&wz(&e.szExeFile)).to_lowercase())); ok = Process32NextW(s, &mut e).is_ok(); }
    let _ = CloseHandle(s);
    o
}
/// Programmes qui utilisent le micro ou la caméra, et depuis quand, d'après le registre de confidentialité de Windows.
unsafe fn en_usage(quoi: &str) -> Vec<(String, i64)> {
    unsafe fn cherche(k: HKEY, fond: bool, o: &mut Vec<(String, i64)>) {
        for i in 0..400 {
            let mut n = [0u16; 512];
            let mut l = n.len() as u32;
            if RegEnumKeyExW(k, i, Some(PWSTR(n.as_mut_ptr())), &mut l, None, None, None, None).is_err() { return; }
            let mut s = HKEY::default();
            if RegOpenKeyExW(k, PCWSTR(n.as_ptr()), None, KEY_READ, &mut s).is_err() { continue; }
            let nom = wz(&n);
            if fond && nom == "NonPackaged" { cherche(s, false, o); } else {
                let lit = |v: PCWSTR| { let (mut x, mut t) = (0u64, 8u32); RegQueryValueExW(s, v, None, None, Some(&mut x as *mut _ as *mut u8), Some(&mut t)).is_ok().then_some(x) };
                let d = lit(w!("LastUsedTimeStart")).unwrap_or(0);
                if d != 0 && lit(w!("LastUsedTimeStop")) == Some(0) { o.push((if fond { nom.to_lowercase() } else { radical(&nom.replace('#', "\\")).to_lowercase() }, (d / 10_000_000) as i64 - 11_644_473_600)); }
            }
            let _ = RegCloseKey(s);
        }
    }
    let mut o = vec![];
    let mut k = HKEY::default();
    if RegOpenKeyExW(HKEY_CURRENT_USER, &hs(&format!("Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\{quoi}")), None, KEY_READ, &mut k).is_ok() { cherche(k, true, &mut o); let _ = RegCloseKey(k); }
    o
}
/// 1 Chromium, 2 Firefox, 3 Opera, 0 autre.
fn famille(exe: &str) -> u8 {
    match exe { "chrome" | "msedge" | "brave" | "vivaldi" | "thorium" | "arc" | "chromium" => 1, "firefox" | "zen" | "librewolf" | "waterfox" | "floorp" => 2, "opera" => 3, _ => 0 }
}
/// Fichiers que les navigateurs sont en train d'écrire dans Téléchargements.
fn telechargements(poids: &mut HashMap<std::path::PathBuf, (u64, Instant, f64)>) -> Vec<Telecharge> {
    let mut o = vec![];
    let Some(d) = std::env::var_os("ILOTS_TELECHARGEMENTS").map(Into::into).or_else(crate::catalogue::telechargements) else { return o };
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
            std::fs::read_dir(&d).ok().into_iter().flatten().flatten().filter(|g| g.path().extension().map(|e| e.to_string_lossy().to_lowercase() == x).unwrap_or(false) && g.metadata().map(|m| m.len() == 0).unwrap_or(false)).map(|g| g.file_name().to_string_lossy().to_string()).next().unwrap_or(b)
        } else { b };
        o.push(Telecharge { nom, octets: n, debit: e.2, famille: fam });
    }
    o.sort_by_key(|t| std::cmp::Reverse(t.debit as u64));
    o
}
/// « 37 % Extraction de photos.zip » : l'avancement écrit dans le titre, comme le font la copie de fichiers et 7-Zip.
pub fn avancement(t: &str, exe: &str) -> Option<(f32, String)> {
    let i = t.find('%')?;
    // « Budget 20 % » ou « 100% Orange Juice » ne sont pas des avancements : le nombre ouvre le titre, sauf chez ceux qu'on connaît
    let connu = ["explorer", "7z", "winrar", "handbrake", "nanazip", "peazip", "bandizip", "setup", "install", "ffmpeg", "windowsterminal"].iter().any(|k| exe.contains(k));
    let av = t[..i].trim_end_matches([' ', '\u{a0}', '\u{202f}']);
    let d = av.rfind(|c: char| !(c.is_ascii_digit() || c == ',' || c == '.')).map(|k| k + av[k..].chars().next().unwrap().len_utf8()).unwrap_or(0);
    let v: f32 = av[d..].replace(',', ".").parse().ok()?;
    if !(0.0..=100.0).contains(&v) || (!connu && (d > 1 || v >= 100.0)) { return None; }
    let reste = format!("{} {}", av[..d].trim(), t[i + 1..].trim());
    let reste = reste.trim_matches(|c: char| " -–—:|·()[]".contains(c)).to_string();
    let mut l = reste.chars();
    Some((v, l.next().map(|c| c.to_uppercase().chain(l).collect()).unwrap_or_default()))
}
pub fn haut(a: &Act) -> f32 { match a { Act::Media(_) => 92.0, Act::Son(_) => 40.0, _ => 48.0 } }
/// Quelque chose bouge en permanence dans cette activité.
pub fn vif(a: &Act) -> bool { match a { Act::Media(m) => m.joue, Act::Son(_) | Act::Appel { .. } | Act::Tel(_) => true, _ => false } }

impl Ui {
    fn est_media(&self, a: &Appli, m: &Morceau) -> bool {
        let n = radical(&m.appli).to_lowercase();
        let direct = |a: &Appli| a.epingle.as_ref().map(|e| !e.aumid.is_empty() && e.aumid.eq_ignore_ascii_case(&m.appli)).unwrap_or(false) || a.nom.to_lowercase() == n || a.fens.iter().any(|f| f.aumid.eq_ignore_ascii_case(&m.appli) || (!f.exe.is_empty() && radical(&f.exe).to_lowercase() == n));
        // identifiant inconnu (Firefox, Zen...) : le titre du morceau est dans celui de la fenêtre
        direct(a) || (!self.ep.iter().chain(&self.ouv).any(direct) && m.titre.chars().count() > 3 && a.fens.iter().any(|f| f.titre.contains(&m.titre)))
    }
    pub fn cle_son(a: &Appli) -> Option<String> { a.fens.first().map(|f| radical(&f.exe).to_lowercase()).or_else(|| a.epingle.as_ref().filter(|e| !e.exe.is_empty()).map(|e| radical(&e.exe).to_lowercase())).filter(|c| !c.is_empty()) }
    /// Activités d'une appli, la plus importante d'abord. Avec `f`, seulement ce qui revient à cette fenêtre.
    pub fn activites(&self, a: &Appli, f: Option<&Fen>) -> Vec<Act> {
        let mut o = vec![];
        if !self.cfg.activites { return o; }
        let rang = |h: isize| self.mru.iter().position(|x| *x == h).unwrap_or(usize::MAX);
        // ce qui vaut pour l'appli entière va à sa fenêtre la plus récente
        let chef = f.map(|f| a.fens.iter().min_by_key(|x| rang(x.h)).map(|x| x.h == f.h).unwrap_or(true)).unwrap_or(true);
        let exe = Self::cle_son(a).unwrap_or_default();
        let e = etat();
        let ici = |l: &[(String, i64)]| l.iter().find(|x| x.0 == exe || a.fens.iter().any(|f| f.aumid.split_once('!').map(|p| p.0.eq_ignore_ascii_case(&x.0)).unwrap_or(false))).map(|x| x.1);
        let (mi, ca) = (ici(&e.micro), ici(&e.camera));
        if chef { if let Some(d) = mi.into_iter().chain(ca).min() { o.push(Act::Appel { micro: mi.is_some(), camera: ca.is_some(), depuis: d }); } }
        let mut medias: Vec<Morceau> = if actif() { media::toutes() } else { vec![] };
        if let Some(m) = self.media.lock().unwrap().clone() { medias.retain(|x| x.appli != m.appli); medias.insert(0, m); }
        medias.sort_by_key(|m| !m.joue);
        let m = medias.into_iter().find(|m| self.est_media(a, m)).filter(|m| match f {
            Some(f) if a.fens.iter().any(|x| x.titre.contains(&m.titre)) => f.titre.contains(&m.titre),
            _ => chef,
        });
        let media = m.is_some();
        if let Some(m) = m { o.push(Act::Media(m)); }
        let fam = famille(&exe);
        if fam == 0 { for x in a.fens.iter().filter(|x| f.map(|f| f.h == x.h).unwrap_or(true)) { if let Some((v, t)) = avancement(&x.titre, &exe) { o.push(Act::Avance(v, t)); break; } } }
        else if chef {
            // deux navigateurs de la même famille : c'est le dernier utilisé qui télécharge
            let premier = self.ep.iter().chain(&self.ouv).filter(|x| !x.fens.is_empty() && Self::cle_son(x).map(|c| famille(&c) == fam).unwrap_or(false)).min_by_key(|x| x.fens.iter().map(|f| rang(f.h)).min());
            if premier.map(|x| x.cle == a.cle).unwrap_or(true) { if let Some(t) = e.tel.iter().find(|t| t.famille == fam) { o.push(Act::Tel(t.clone())); } }
        }
        let son = e.sons.get(&exe).copied().filter(|s| s.entendu);
        drop(e);
        if chef {
            let n = self.ile.notifs.lock().unwrap();
            let l: Vec<&Notif> = n.l.iter().filter(|n| epoch() - n.quand < 6 * 3600 && ((!n.aumid.is_empty() && (a.fens.iter().any(|f| f.aumid.eq_ignore_ascii_case(&n.aumid)) || a.epingle.as_ref().map(|e| e.aumid.eq_ignore_ascii_case(&n.aumid)).unwrap_or(false))) || (!n.appli.is_empty() && n.appli.eq_ignore_ascii_case(&a.nom)))).collect();
            if let Some(x) = l.first() { o.push(Act::Notif((*x).clone(), l.len())); }
            if let Some(s) = son { if f.is_none() || !media { o.push(Act::Son(s)); } }
        }
        o
    }
    /// Barres qui suivent le vrai niveau du son ; sans mesure, elles ondulent doucement.
    pub unsafe fn egaliseur(&mut self, x: f32, y: f32, h: f32, niveau: Option<f32>, joue: bool) {
        let t = self.ile.depart.elapsed().as_secs_f32();
        for k in 0..5 {
            let q = k as f32;
            let vague = 0.55 + 0.45 * (t * (6.1 + q * 1.7) + q * 1.9).sin();
            let v = if !joue { 0.0 } else { niveau.map(|n| n.sqrt().min(1.0)).unwrap_or(0.75) * vague };
            let l = 3.0 + (h - 3.0) * v;
            self.g.rr(R::new(x + q * 4.4, y - l / 2.0, 2.6, l), 1.3, bl(if joue { 0.95 } else { 0.45 }));
        }
    }
    unsafe fn pochette_de(&mut self, m: &Morceau, r: R, ray: f32) {
        match &m.pochette {
            Some((k, p)) => self.g.image(*k, p, r, 1.0),
            None => { self.g.rr(r, ray, bl(0.13)); note(&self.g, r.cx(), r.cy(), r.w * 0.45, bl(0.85), m.joue); }
        }
    }
    unsafe fn icone_act(&mut self, a: &Act, x: f32, y: f32, t: f32) {
        let c = bl(0.96);
        match a {
            Act::Appel { micro, .. } => dessine_geste(&self.g, if *micro { 0 } else { 1 }, x, y, t, c),
            Act::Avance(p, _) => anneau(&self.g, x, y, t * 0.5, t * 0.17, Some(*p)),
            Act::Tel(_) => { let d = t * 0.42; let e = (t * 0.11).max(1.5); self.g.trait_((x, y - d), (x, y + d * 0.45), c, e); self.g.poly(&[(x - d * 0.62, y - d * 0.1), (x, y + d * 0.5), (x + d * 0.62, y - d * 0.1)], false, c, e); self.g.trait_((x - d * 0.85, y + d), (x + d * 0.85, y + d), c, e); }
            Act::Notif(n, _) => match &n.logo {
                Some((k, im)) => { let z = (t * 1.25 / im.w as f32).min(t * 1.25 / im.h as f32); let (w, h) = (im.w as f32 * z, im.h as f32 * z); self.g.image(*k, im, R::new(x - w / 2.0, y - h / 2.0, w, h), 1.0); }
                None => cloche(&self.g, x, y, t, c),
            },
            Act::Son(s) => haut_parleur(&self.g, x, y, t, c, Some((s.vol, s.muet))),
            Act::Media(_) => {}
        }
    }
    /// Carte d'une activité dans l'aperçu de la barre.
    pub unsafe fn carte_activite(&mut self, r: R, p: (f32, f32), appli: &Appli, a: &Act) {
        self.g.rr(r, 12.0, bl(0.075));
        let niveau = Self::cle_son(appli).and_then(|c| etat().sons.get(&c).filter(|s| s.entendu).map(|s| if s.muet { 0.0 } else { s.niveau }));
        let deux = |u: &mut Ui, x: f32, fin: f32, a: &str, b: &str| {
            u.g.txt(a, R::new(x, r.y + 7.0, fin - x, 18.0), 12.5, 600, Al::G, bl(0.97));
            u.g.txt(b, R::new(x, r.y + 24.0, fin - x, 17.0), 11.0, 500, Al::G, bl(0.60));
        };
        let x = r.x + 46.0;
        match a {
            Act::Media(m) => {
                self.pochette_de(m, R::new(r.x + 9.0, r.y + 9.0, 40.0, 40.0), 9.0);
                let fin = r.right() - 40.0;
                self.g.txt(&m.titre, R::new(r.x + 59.0, r.y + 9.0, fin - r.x - 59.0, 21.0), 13.0, 700, Al::G, bl(0.98));
                self.g.txt(&m.artiste, R::new(r.x + 59.0, r.y + 29.0, fin - r.x - 59.0, 18.0), 11.5, 500, Al::G, bl(0.62));
                self.egaliseur(r.right() - 32.0, r.y + 28.0, 16.0, niveau, m.joue);
                let y = r.y + 70.0;
                for (i, k) in [1u8, 0, 2].into_iter().enumerate() {
                    let c = R::new(r.x + 8.0 + i as f32 * 31.0, y - 14.0, 28.0, 28.0);
                    let s = c.has(p.0, p.1);
                    if s { self.g.rond(c.cx(), c.cy(), 14.0, bl(0.15)); }
                    let (x, q, co) = (c.cx(), if k == 1 { -1.0 } else { 1.0 }, bl(if s { 1.0 } else { 0.88 }));
                    if k == 0 { if m.joue { for d in [-4.4, 1.2] { self.g.rr(R::new(x + d, y - 6.0, 3.2, 12.0), 1.0, co); } } else { self.g.poly(&[(x - 4.0, y - 6.5), (x - 4.0, y + 6.5), (x + 7.0, y)], true, co, 0.0); } }
                    else { self.g.poly(&[(x - q * 5.0, y - 5.0), (x - q * 5.0, y + 5.0), (x + q * 3.6, y)], true, co, 0.0); self.g.trait_((x + q * 5.0, y - 4.2), (x + q * 5.0, y + 4.2), co, 1.6); }
                    self.menu_zone(c, Action::Media(m.appli.clone(), k));
                }
                // le curseur se déplace quand c'est le morceau que suit Windows
                let sien = self.media.lock().unwrap().as_ref().map(|x| x.appli == m.appli).unwrap_or(false);
                let b = R::new(r.x + 110.0, y - 10.0, r.w - 110.0 - if m.duree > 0.0 { 50.0 } else { 12.0 }, 20.0);
                let mut part = if m.duree > 0.0 { (m.position() / m.duree) as f32 } else { 0.0 };
                if m.duree > 0.0 {
                    let tire = sien && self.tire(&Action::Position);
                    if tire { part = ((p.0 - b.x) / b.w).clamp(0.0, 1.0); }
                    glissiere(&self.g, b, part, sien && (tire || b.has(p.0, p.1)), true);
                    if sien { self.menu_zone(b, Action::Position); }
                    self.g.txt(&format!("-{}", chrono((m.duree * (1.0 - part as f64)).max(0.0))), R::new(b.right() + 2.0, y - 10.0, 37.0, 20.0), 10.5, 500, Al::D, bl(0.6));
                } else { self.g.txt(if m.joue { "En lecture" } else { "En pause" }, b, 11.0, 500, Al::G, bl(0.55)); }
            }
            Act::Appel { micro, camera, depuis } => {
                self.icone_act(a, r.x + 24.0, r.cy(), 17.0);
                deux(self, x, r.right() - 74.0, if *micro && *camera { "Appel vidéo" } else if *micro { "Micro utilisé" } else { "Caméra utilisée" }, &appli.nom);
                self.g.rond(r.right() - 16.0, r.cy(), 3.5, D2D1_ROUGE);
                self.g.txt(&chrono((epoch() - depuis).max(0) as f64), R::new(r.right() - 84.0, r.y, 60.0, r.h), 13.0, 600, Al::D, bl(0.95));
            }
            Act::Avance(v, t) => {
                self.icone_act(a, r.x + 24.0, r.cy(), 19.0);
                self.g.txt(if t.is_empty() { "En cours" } else { t }, R::new(x, r.y + 7.0, r.right() - 60.0 - x, 18.0), 12.5, 600, Al::G, bl(0.97));
                self.g.txt(&format!("{v:.0} %"), R::new(r.right() - 62.0, r.y + 7.0, 50.0, 18.0), 12.5, 600, Al::D, bl(0.95));
                glissiere(&self.g, R::new(x, r.y + 27.0, r.right() - 12.0 - x, 12.0), v / 100.0, false, true);
            }
            Act::Tel(t) => {
                self.icone_act(a, r.x + 24.0, r.cy(), 18.0);
                deux(self, x, r.right() - 12.0, if t.nom.is_empty() { "Téléchargement" } else { &t.nom }, &taille_et_debit(t));
            }
            Act::Notif(n, k) => {
                self.icone_act(a, r.x + 24.0, r.cy(), 18.0);
                let fin = if *k > 1 { 44.0 } else { 12.0 };
                deux(self, x, r.right() - fin, &n.titre, if n.texte.is_empty() { &n.appli } else { &n.texte });
                if *k > 1 { let c = R::new(r.right() - 38.0, r.cy() - 10.0, 27.0, 20.0); self.g.rr(c, 10.0, bl(0.95)); self.g.txt(&(*k).min(99).to_string(), c, 11.5, 700, Al::C, gris(0.05, 1.0)); }
            }
            Act::Son(s) => {
                let c = R::new(r.x + 6.0, r.y + 4.0, 34.0, 32.0);
                if c.has(p.0, p.1) { self.g.rr(c, 9.0, bl(0.14)); }
                self.icone_act(a, c.cx(), c.cy(), 16.0);
                let Some(cle) = Self::cle_son(appli) else { return };
                self.menu_zone(c, Action::MuetDe(cle.clone()));
                let b = R::new(x, r.y + 10.0, r.w - 46.0 - 46.0, 20.0);
                let act = Action::VolumeDe(cle);
                let tire = self.tire(&act);
                glissiere(&self.g, b, s.vol, !s.muet && (tire || b.has(p.0, p.1)), !s.muet);
                self.menu_zone(b, act);
                self.egaliseur(r.right() - 32.0, r.cy(), 15.0, Some(s.niveau), !s.muet);
            }
        }
    }
    /// Ligne compacte sous l'aperçu, dans Alt+Tab.
    pub unsafe fn bande_activite(&mut self, r: R, appli: &Appli, a: &Act) {
        self.g.rr(r, 9.0, bl(0.10));
        let y = r.cy();
        let niveau = Self::cle_son(appli).and_then(|c| etat().sons.get(&c).filter(|s| s.entendu).map(|s| if s.muet { 0.0 } else { s.niveau }));
        let (t, mut fin, mut barre) = match a {
            Act::Media(m) => (if m.artiste.is_empty() { m.titre.clone() } else { format!("{} · {}", m.titre, m.artiste) }, 34.0, (m.duree > 0.0).then(|| (m.position() / m.duree) as f32)),
            Act::Appel { micro, camera, .. } => (if *micro && *camera { "Appel vidéo" } else if *micro { "Micro" } else { "Caméra" }.to_string(), 66.0, None),
            Act::Avance(v, t) => (if t.is_empty() { "En cours".into() } else { t.clone() }, 44.0, Some(v / 100.0)),
            Act::Tel(t) => (taille_et_debit(t), 10.0, None),
            Act::Notif(n, _) => (if n.texte.is_empty() || n.titre == n.texte { n.titre.clone() } else { format!("{} : {}", n.titre, n.texte) }, 10.0, None),
            Act::Son(s) => (if s.muet { "Son coupé" } else { "Son en cours" }.to_string(), 34.0, None),
        };
        match a { Act::Media(m) => self.pochette_de(m, R::new(r.x + 3.0, r.y + 3.0, r.h - 6.0, r.h - 6.0), 6.0), _ => self.icone_act(a, r.x + r.h / 2.0, y, 14.0) }
        if r.w < 130.0 { fin = 6.0; barre = None; }
        let x = r.x + r.h + 5.0;
        self.g.txt(&t, R::new(x, r.y, r.right() - fin - x, r.h - if barre.is_some() { 3.0 } else { 0.0 }), 11.5, 600, Al::G, bl(0.94));
        if r.w >= 130.0 { match a {
            Act::Media(m) => self.egaliseur(r.right() - 29.0, y - 1.0, 13.0, niveau, m.joue),
            Act::Son(s) => self.egaliseur(r.right() - 29.0, y, 13.0, Some(s.niveau), !s.muet),
            Act::Appel { depuis, .. } => { self.g.txt(&chrono((epoch() - depuis).max(0) as f64), R::new(r.right() - 74.0, r.y, 54.0, r.h), 11.5, 600, Al::D, bl(0.95)); self.g.rond(r.right() - 11.0, y, 3.0, D2D1_ROUGE); }
            Act::Avance(v, _) => self.g.txt(&format!("{v:.0} %"), R::new(r.right() - 46.0, r.y, 38.0, r.h - 3.0), 11.5, 600, Al::D, bl(0.95)),
            _ => {}
        } }
        if let Some(v) = barre { let b = R::new(x, r.bottom() - 5.0, r.right() - 10.0 - x, 2.0); self.g.rr(b, 1.0, bl(0.18)); if v > 0.0 { self.g.rr(R::new(b.x, b.y, (b.w * v.clamp(0.0, 1.0)).max(2.0), 2.0), 1.0, bl(0.95)); } }
    }
    /// Rendu d'essai des aperçus.
    pub unsafe fn activites_demo(&mut self, dossier: &str) {
        for (z, n) in [(Zone::Ouverte("Spotify".into()), "a_musique"), (Zone::Epinglee("Discord".into()), "a_appel"), (Zone::Epinglee("Opera".into()), "a_tel"), (Zone::Ouverte("Bloc-notes".into()), "a_avance")] { self.menu_demo(z, &format!("{dossier}/menu_{n}.bgra")); }
        self.alt_demo(&format!("{dossier}/menu_alt.bgra"));
    }
    /// Grande pochette, à la place d'une fenêtre réduite.
    pub unsafe fn grande_pochette(&mut self, m: &Morceau, r: R) -> bool {
        if m.pochette.is_none() { return false; }
        let d = (r.h - 14.0).min(r.w - 14.0).max(20.0);
        self.pochette_de(m, R::new(r.cx() - d / 2.0, r.cy() - d / 2.0, d, d), 10.0);
        true
    }
}
const D2D1_ROUGE: windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F = windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F { r: 1.0, g: 0.27, b: 0.23, a: 1.0 };
fn taille_et_debit(t: &Telecharge) -> String {
    let mo = t.octets as f64 / 1e6;
    let p = if mo >= 1000.0 { format!("{} Go", virg(mo / 1000.0, 2)) } else { format!("{mo:.0} Mo") };
    if t.debit > 1000.0 { format!("{p} · {}", debit(t.debit)) } else { p }
}
static ESSAI: AtomicBool = AtomicBool::new(false);
pub fn essai() -> bool { ESSAI.load(SeqCst) }
/// Données factices pour les essais de rendu.
pub fn impose(son: &str, appel: &str, tel: u8) {
    ESSAI.store(true, SeqCst);
    let mut e = etat();
    e.sons.insert(son.into(), Son { niveau: 0.35, vol: 0.7, muet: false, entendu: true });
    e.mixeur = vec![(son.into(), Son { niveau: 0.35, vol: 0.7, muet: false, entendu: true }), ("spotify".into(), Son { niveau: 0.2, vol: 0.45, muet: false, entendu: true })];
    e.micro = vec![(appel.into(), epoch() - 754)];
    e.camera = e.micro.clone();
    e.tel = vec![Telecharge { nom: "ubuntu-26.04-desktop.iso".into(), octets: 2_340_000_000, debit: 24.3e6, famille: tel }];
}
#[cfg(test)]
mod tests { #[test] fn titres() {
    assert_eq!(super::avancement("45% terminé", "x"), Some((45.0, "Terminé".into())));
    assert_eq!(super::avancement("Extraction 7,5 % - a.zip", "7zg"), Some((7.5, "Extraction - a.zip".into())));
    assert_eq!(super::avancement("Budget 20 %", "excel"), None); assert_eq!(super::avancement("100% Orange Juice", "x"), None); assert_eq!(super::avancement("Promo % folle", "7z"), None);
} }
