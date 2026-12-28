//! Mesures système : une passe par seconde, sur un fil à part, en pause pendant les jeux.
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Performance::*;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::GetSystemTimes;

#[derive(Clone, Default)]
pub struct Mesures {
    pub cpu: f32, pub ram: f32, pub ram_util: f64, pub ram_tot: f64,
    pub gpu: Option<f32>, pub vram: Option<f64>, pub gpu_w: Option<f32>, pub gpu_deg: Option<f32>, pub cpu_w: Option<f32>,
    pub disque: Option<f64>, pub recu: f64, pub envoye: f64, pub reseau: Reseau,
    /// Force du Wi-Fi, de 0 à 3 arcs ; None si inconnue.
    pub signal: Option<u8>,
    /// Part de la carte graphique prise par le fond animé.
    pub gpu_fond: f32,
    pub h_cpu: VecDeque<f32>, pub h_ram: VecDeque<f32>, pub h_gpu: VecDeque<f32>,
    /// nom, % processeur, octets de mémoire
    pub top: Vec<(String, f32, u64)>,
}
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Reseau { #[default] Aucun, Wifi, Cable }
#[derive(Default)]
pub struct Reglages { pub pause: AtomicBool, pub details: AtomicBool }
pub type Partage = Arc<Mutex<Mesures>>;
type Procs = Vec<(u32, String, u64, u64)>;
static NOMS: Mutex<Option<Arc<Procs>>> = Mutex::new(None);
/// Dernière liste des programmes, relevée ici toutes les trois secondes : l'affichage n'a pas à la refaire.
pub fn noms() -> Arc<Procs> { NOMS.lock().unwrap().clone().unwrap_or_default() }
static FIL: std::sync::OnceLock<std::thread::Thread> = std::sync::OnceLock::new();
/// Le menu s'ouvre : la première mesure n'attend pas la seconde suivante.
pub fn reveille() { if let Some(f) = FIL.get() { f.unpark(); } }

pub fn demarre(reveil: impl Fn() + Send + 'static) -> (Partage, Arc<Reglages>) {
    let p: Partage = Default::default();
    let r: Arc<Reglages> = Default::default();
    let (p2, r2) = (p.clone(), r.clone());
    std::thread::spawn(move || unsafe { boucle(p2, r2, reveil) });
    (p, r)
}
fn ft(f: FILETIME) -> u64 { (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64 }

struct Pdh { q: PDH_HQUERY, c: HashMap<&'static str, PDH_HCOUNTER> }
impl Pdh {
    unsafe fn new() -> Option<Pdh> {
        let mut q = PDH_HQUERY::default();
        if PdhOpenQueryW(None, 0, &mut q) != 0 { return None; }
        let mut c = HashMap::new();
        for (n, ch) in [("gpu", w!("\\GPU Engine(*)\\Utilization Percentage")), ("vram", w!("\\GPU Adapter Memory(*)\\Dedicated Usage")),
                        ("disque", w!("\\PhysicalDisk(_Total)\\% Idle Time")), ("watt", w!("\\Energy Meter(*)\\Power"))] {
            let mut h = PDH_HCOUNTER::default();
            if PdhAddEnglishCounterW(q, ch, 0, &mut h) == 0 { c.insert(n, h); }
        }
        PdhCollectQueryData(q);
        Some(Pdh { q, c })
    }
    /// Toutes les instances d'un compteur : (nom, valeur).
    unsafe fn liste(&self, n: &str) -> Vec<(String, f64)> {
        let Some(h) = self.c.get(n) else { return vec![] };
        let (mut t, mut nb) = (0u32, 0u32);
        PdhGetFormattedCounterArrayW(*h, PDH_FMT_DOUBLE, &mut t, &mut nb, None);
        if t == 0 { return vec![]; }
        let mut b = vec![0u64; t as usize / 8 + 2];
        t = (b.len() * 8) as u32;
        if PdhGetFormattedCounterArrayW(*h, PDH_FMT_DOUBLE, &mut t, &mut nb, Some(b.as_mut_ptr() as _)) != 0 { return vec![]; }
        let l = std::slice::from_raw_parts(b.as_ptr() as *const PDH_FMT_COUNTERVALUE_ITEM_W, nb as usize);
        l.iter().filter(|i| i.FmtValue.CStatus < 2).map(|i| (i.szName.to_string().unwrap_or_default(), i.FmtValue.Anonymous.doubleValue)).collect()
    }
}

/// Puissance et température des cartes AMD, via la bibliothèque installée avec le pilote.
struct Adl { h: *mut std::ffi::c_void, f: unsafe extern "C" fn(*mut std::ffi::c_void, i32, *mut AdlLog) -> i32, carte: i32 }
#[repr(C)] struct AdlLog { taille: i32, capteurs: [[i32; 2]; 256] }
unsafe extern "C" fn adl_mem(n: i32) -> *mut std::ffi::c_void {
    windows::Win32::System::Com::CoTaskMemAlloc(n.max(0) as usize)
}
impl Adl {
    unsafe fn new() -> Option<Adl> {
        let l = LoadLibraryExW(w!("atiadlxx.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        type Cree = unsafe extern "C" fn(unsafe extern "C" fn(i32) -> *mut std::ffi::c_void, i32, *mut *mut std::ffi::c_void) -> i32;
        type Log = unsafe extern "C" fn(*mut std::ffi::c_void, i32, *mut AdlLog) -> i32;
        let cree: Cree = std::mem::transmute(GetProcAddress(l, s!("ADL2_Main_Control_Create"))?);
        let f: Log = std::mem::transmute(GetProcAddress(l, s!("ADL2_New_QueryPMLogData_Get"))?);
        let mut h = std::ptr::null_mut();
        if cree(adl_mem, 1, &mut h) != 0 { return None; }
        // un processeur Ryzen a aussi sa petite puce graphique : on garde la carte la plus gourmande
        let mut mieux: Option<(i32, i32)> = None;
        for i in 0..16 {
            if let Some((w, _)) = Self::lit(h, f, i) { if mieux.map(|m| w.unwrap_or(0) > m.1).unwrap_or(true) { mieux = Some((i, w.unwrap_or(0))); } }
        }
        mieux.map(|(carte, _)| Adl { h, f, carte })
    }
    unsafe fn lit(h: *mut std::ffi::c_void, f: unsafe extern "C" fn(*mut std::ffi::c_void, i32, *mut AdlLog) -> i32, i: i32) -> Option<(Option<i32>, Option<i32>)> {
        let mut l = AdlLog { taille: std::mem::size_of::<AdlLog>() as i32, capteurs: [[0; 2]; 256] };
        if f(h, i, &mut l) != 0 { return None; }
        let c = |n: usize, max: i32| (l.capteurs[n][0] != 0 && l.capteurs[n][1] > 0 && l.capteurs[n][1] < max).then_some(l.capteurs[n][1]);
        let r = (c(23, 1000), c(8, 130)); // PMLOG_ASIC_POWER, PMLOG_TEMPERATURE_EDGE
        (r.0.is_some() || r.1.is_some()).then_some(r)
    }
}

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
unsafe fn reseau() -> (Reseau, Option<(u32, u64, u64)>) {
    let mut i = 0;
    if GetBestInterface(u32::from_ne_bytes([1, 1, 1, 1]), &mut i) != 0 { return (Reseau::Aucun, None); }
    let mut r = MIB_IF_ROW2 { InterfaceIndex: i, ..Default::default() };
    if GetIfEntry2(&mut r).0 != 0 { return (Reseau::Aucun, None); }
    (if r.Type == 71 { Reseau::Wifi } else { Reseau::Cable }, Some((i, r.InOctets, r.OutOctets)))
}
/// Force du Wi-Fi telle que Windows l'affiche (0 à 5 barres), sans demander la localisation.
fn signal() -> Option<u8> {
    use windows::Networking::Connectivity::*;
    let lit = |p: ConnectionProfile| p.IsWlanConnectionProfile().ok().filter(|w| *w).and_then(|_| p.GetSignalBars().ok()?.Value().ok());
    // derrière un VPN, la connexion principale n'est pas le Wi-Fi lui-même
    let b = NetworkInformation::GetInternetConnectionProfile().ok().and_then(lit).or_else(|| NetworkInformation::GetConnectionProfiles().ok()?.into_iter().filter(|p| p.GetNetworkConnectivityLevel().map(|n| n != NetworkConnectivityLevel::None).unwrap_or(false)).find_map(lit))?;
    Some(match b { 0 => 0, 1 => 1, 2 | 3 => 2, _ => 3 })
}
fn pousse(h: &mut VecDeque<f32>, v: f32) { if h.len() >= 60 { h.pop_front(); } h.push_back(v); }

unsafe fn boucle(p: Partage, r: Arc<Reglages>, reveil: impl Fn()) {
    let pdh = Pdh::new();
    let adl = Adl::new();
    let mut coeurs = SYSTEM_INFO::default();
    GetSystemInfo(&mut coeurs);
    let nc = coeurs.dwNumberOfProcessors.max(1) as f64;
    let mut av: Option<(u64, u64)> = None;
    let mut net: Option<(u32, u64, u64, Instant)> = None;
    let mut procs: HashMap<u32, u64> = HashMap::new();
    let mut t_procs = Instant::now();
    let mut sig: (Option<Instant>, Option<u8>) = (None, None);
    let mut tour = 1u32;
    let _ = FIL.set(std::thread::current());
    loop {
        if r.pause.load(Relaxed) { av = None; net = None; std::thread::sleep(Duration::from_millis(500)); continue; }
        let mut m = p.lock().unwrap().clone();
        let (mut i, mut k, mut u) = Default::default();
        if GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u)).is_ok() {
            let (i, t) = (ft(i), ft(k) + ft(u));
            if let Some((i0, t0)) = av { if t > t0 { m.cpu = (100.0 * (1.0 - i.saturating_sub(i0) as f64 / (t - t0) as f64)).clamp(0.0, 100.0) as f32; } }
            av = Some((i, t));
        }
        let mut s = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        if GlobalMemoryStatusEx(&mut s).is_ok() {
            m.ram = s.dwMemoryLoad as f32; m.ram_tot = s.ullTotalPhys as f64; m.ram_util = (s.ullTotalPhys - s.ullAvailPhys) as f64;
        }
        // compteurs graphiques : une fois sur deux suffit quand aucun menu ne les détaille
        tour = tour.wrapping_add(1);
        if let Some(q) = pdh.as_ref().filter(|_| tour % 2 == 0 || r.details.load(Relaxed)) {
            PdhCollectQueryData(q.q);
            // comme le gestionnaire des tâches : le moteur le plus chargé, tous processus additionnés
            let mut mot: HashMap<String, f64> = HashMap::new();
            let pid = format!("pid_{}_", crate::fond::PID.load(Relaxed));
            m.gpu_fond = 0.0;
            for (n, v) in q.liste("gpu") { if n.starts_with(&pid) { m.gpu_fond = m.gpu_fond.max(v as f32); } if let Some(x) = n.find("luid_") { *mot.entry(n[x..].to_string()).or_default() += v; } }
            m.gpu = if mot.is_empty() { None } else { Some(mot.values().cloned().fold(0.0, f64::max).min(100.0) as f32) };
            m.vram = q.liste("vram").into_iter().map(|x| x.1).fold(None, |a: Option<f64>, b| Some(a.unwrap_or(0.0).max(b)));
            m.disque = q.liste("disque").first().map(|x| (100.0 - x.1).clamp(0.0, 100.0));
            m.cpu_w = q.liste("watt").into_iter().filter(|x| { let n = x.0.to_uppercase(); n.contains("PKG") || n.contains("PACKAGE") })
                .map(|x| (x.1 / 1000.0) as f32).find(|w| *w > 0.0 && *w < 1000.0);
        }
        if let Some(a) = &adl { if let Some((w, d)) = Adl::lit(a.h, a.f, a.carte) { m.gpu_w = w.map(|x| x as f32); m.gpu_deg = d.map(|x| x as f32); } }
        let (rs, oct) = reseau();
        let change = m.reseau != rs;
        m.reseau = rs;
        if rs != Reseau::Wifi { m.signal = None; sig = (None, None); }
        else if change || sig.0.map(|t| t.elapsed().as_secs() >= 2).unwrap_or(true) {
            // deux relevés identiques avant de bouger : l'icône ne clignote pas à la limite entre deux niveaux
            let s = signal();
            if m.signal.is_none() || s == sig.1 { m.signal = s; }
            sig = (Some(Instant::now()), s);
        }
        let mt = Instant::now();
        (m.recu, m.envoye) = match (oct, net) {
            (Some((i, a, b)), Some((i0, a0, b0, t0))) if i == i0 => {
                let d = (mt - t0).as_secs_f64().max(0.1);
                (a.saturating_sub(a0) as f64 / d, b.saturating_sub(b0) as f64 / d)
            }
            _ => (0.0, 0.0),
        };
        net = oct.map(|(i, a, b)| (i, a, b, mt));
        let details = r.details.load(Relaxed);
        let l = if details || tour % 3 == 0 { let l = Arc::new(processus()); *NOMS.lock().unwrap() = Some(l.clone()); l } else { Default::default() };
        if details {
            let d = t_procs.elapsed().as_secs_f64().max(0.2) * 1e7 * nc;
            t_procs = Instant::now();
            let mut par: HashMap<String, (f32, u64)> = HashMap::new();
            for (pid, n, t, mem) in l.iter() {
                let c = procs.get(pid).map(|t0| t.saturating_sub(*t0) as f64 / d * 100.0).unwrap_or(0.0) as f32;
                let e = par.entry(n.clone()).or_default();
                e.0 += c; e.1 += mem;
            }
            procs = l.iter().map(|x| (x.0, x.2)).collect();
            let mut t: Vec<_> = par.into_iter().map(|(n, (c, b))| (n, c.min(100.0), b)).collect();
            // classement mixte : un gros processeur ou une grosse mémoire méritent d'être vus
            let tot = m.ram_tot.max(1.0);
            t.sort_by(|a, b| (b.1 as f64 + b.2 as f64 / tot * 100.0).total_cmp(&(a.1 as f64 + a.2 as f64 / tot * 100.0)));
            t.truncate(5);
            m.top = t;
        } else { procs.clear(); }
        pousse(&mut m.h_cpu, m.cpu); pousse(&mut m.h_ram, m.ram); if let Some(g) = m.gpu { pousse(&mut m.h_gpu, g); }
        *p.lock().unwrap() = m;
        reveil();
        // réactif quand le menu vient de s'ouvrir : l'affichage nous réveille
        std::thread::park_timeout(Duration::from_secs(1));
    }
}
