//! Fonds d'écran animés. Tout tourne dans un processus à part, enfant d'Îlots : on voit ce qu'il coûte
//! dans le Gestionnaire des tâches, et s'il plante la barre continue.
//! Ce fichier : la bibliothèque, le moteur, et le lien avec le processus principal.
use crate::config::{dossier, ecrit_atomique, journal};
use crate::gfx::Img;
use crate::util::*;
use crate::{applis, galerie};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::Fxc::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

// ---- bibliothèque ----
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Fond {
    /// Fichier, ou « scene:nom » pour les fonds fournis.
    pub chemin: String, pub nom: String,
    pub parallaxe: bool, pub ondes: bool, pub halo: bool, pub trainee: bool, pub force: f32,
    pub lumiere: f32, pub saturation: f32, pub flou: f32, pub vitesse: f32,
    /// remplir, ajuster, etirer
    pub cadrage: String,
    pub teinte: usize,
    /// Fonds ASCII : intensité, et taille des caractères.
    pub intensite: f32, pub taille: f32,
    /// Auteur et licence, pour un fond trouvé en ligne.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub credit: String,
    /// Ce qui empêche de le lire, s'il y a lieu.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub erreur: String,
}
impl Default for Fond { fn default() -> Self { Fond { chemin: String::new(), nom: String::new(), parallaxe: true, ondes: true, halo: false, trainee: false, force: 1.0, lumiere: 1.0, saturation: 1.0, flou: 0.0, vitesse: 1.0, cadrage: "remplir".into(), teinte: 0, intensite: 1.0, taille: 1.0, credit: String::new(), erreur: String::new() } } }
impl Fond {
    pub fn ascii(&self) -> Option<&'static Ascii> { let n = self.scene()?; ASCII.iter().find(|a| a.cle == n) }
    pub fn scene(&self) -> Option<&str> { self.chemin.strip_prefix("scene:") }
}
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Biblio {
    pub liste: Vec<Fond>, pub choix: String,
    /// Fond propre à un écran ; les autres prennent `choix`.
    pub par_ecran: BTreeMap<String, String>,
    pub images_s: u32, pub volume: f32,
    /// true : s'arrête aussi sous une fenêtre agrandie. En plein écran, il s'arrête toujours.
    pub pause_agrandie: bool,
    /// Sur batterie : 0 continuer, 1 ralentir, 2 s'arrêter.
    pub batterie: u8,
    /// Changer de fond toutes les N minutes ; 0 : jamais.
    pub rotation_min: u32,
    /// false : aucun fond ne réagit à la souris.
    pub souris: bool,
    /// Images par seconde des fonds ASCII : 15, 30 ou 60.
    pub ascii_s: u32,
    /// Interne : version des réglages par défaut déjà appliqués.
    pub version: u32,
}
/// Fonds en caractères colorés : (scène, trois couleurs, halo).
pub struct Ascii { pub cle: &'static str, pub nom: &'static str, c: [[f32; 3]; 3], halo: f32, vignette: &'static [u8], pret: &'static [u8] }
pub const ASCII: [Ascii; 11] = [
    Ascii { cle: "vagues", nom: "Vagues ASCII", c: [[0.10, 0.80, 0.80], [0.045, 0.16, 0.46], [1.0, 0.70, 0.27]], halo: 0.26, vignette: include_bytes!("vignettes/vagues.jpg"), pret: include_bytes!("ascii/vagues.cso") },
    Ascii { cle: "aurore", nom: "Aurore boréale", c: [[0.18, 0.95, 0.55], [0.12, 0.62, 0.88], [0.62, 0.24, 0.92]], halo: 0.30, vignette: include_bytes!("vignettes/aurore.jpg"), pret: include_bytes!("ascii/aurore.cso") },
    Ascii { cle: "lave", nom: "Coulée de lave", c: [[1.0, 0.74, 0.22], [1.0, 0.36, 0.06], [0.55, 0.05, 0.03]], halo: 0.34, vignette: include_bytes!("vignettes/lave.jpg"), pret: include_bytes!("ascii/lave.cso") },
    Ascii { cle: "trou", nom: "Trou noir", c: [[1.0, 0.8, 0.42], [1.0, 0.42, 0.13], [0.46, 0.16, 0.62]], halo: 0.34, vignette: include_bytes!("vignettes/trou.jpg"), pret: include_bytes!("ascii/trou.cso") },
    Ascii { cle: "neon", nom: "Néon sous la pluie", c: [[1.0, 0.16, 0.62], [0.1, 0.78, 1.0], [0.56, 0.3, 1.0]], halo: 0.36, vignette: include_bytes!("vignettes/neon.jpg"), pret: include_bytes!("ascii/neon.cso") },
    Ascii { cle: "lune", nom: "Lune et cerisier", c: [[1.0, 0.52, 0.7], [0.24, 0.27, 0.62], [1.0, 0.93, 0.78]], halo: 0.26, vignette: include_bytes!("vignettes/lune.jpg"), pret: include_bytes!("ascii/lune.cso") },
    Ascii { cle: "koi", nom: "Bassin de koïs", c: [[0.92, 0.17, 0.07], [0.95, 0.88, 0.76], [0.13, 0.42, 0.28]], halo: 0.62, vignette: include_bytes!("vignettes/koi.jpg"), pret: include_bytes!("ascii/koi.cso") },
    Ascii { cle: "meduse", nom: "Méduses", c: [[0.14, 0.33, 1.0], [0.62, 0.8, 1.0], [1.0, 0.48, 0.5]], halo: 0.72, vignette: include_bytes!("vignettes/meduse.jpg"), pret: include_bytes!("ascii/meduse.cso") },
    Ascii { cle: "phare", nom: "Phare dans la brume", c: [[0.36, 0.47, 0.62], [1.0, 0.74, 0.36], [0.74, 0.8, 0.86]], halo: 0.8, vignette: include_bytes!("vignettes/phare.jpg"), pret: include_bytes!("ascii/phare.cso") },
    Ascii { cle: "lucioles", nom: "Sous-bois aux lucioles", c: [[0.22, 0.5, 0.15], [1.0, 0.88, 0.3], [0.4, 0.3, 0.15]], halo: 0.85, vignette: include_bytes!("vignettes/lucioles.jpg"), pret: include_bytes!("ascii/lucioles.cso") },
    Ascii { cle: "dunes", nom: "Dunes au crépuscule", c: [[0.86, 0.4, 0.32], [1.0, 0.72, 0.58], [0.36, 0.07, 0.14]], halo: 0.55, vignette: include_bytes!("vignettes/dunes.jpg"), pret: include_bytes!("ascii/dunes.cso") },
];
pub const SCENES: [(&str, &str); 6] = [("caracteres", "Caractères"), ("encre", "Encre"), ("points", "Points"), ("etoiles", "Étoiles"), ("relief", "Relief"), ("pluie", "Pluie de code")];
pub const TEINTES: [[f32; 3]; 6] = [[0.92, 0.93, 0.95], [0.30, 0.62, 1.0], [0.25, 0.95, 0.72], [0.68, 0.45, 1.0], [1.0, 0.55, 0.25], [1.0, 0.35, 0.45]];
pub const VIDEOS: [&str; 14] = ["mp4", "m4v", "mov", "mkv", "webm", "avi", "wmv", "mpg", "mpeg", "ts", "m2ts", "3gp", "asf", "ogv"];
pub const IMAGES: [&str; 11] = ["gif", "png", "jpg", "jpeg", "bmp", "webp", "tif", "tiff", "heic", "avif", "jxl"];
impl Default for Biblio { fn default() -> Self { Biblio { liste: vec![], choix: "scene:vagues".into(), par_ecran: BTreeMap::new(), images_s: 60, volume: 0.0, pause_agrandie: true, batterie: 1, rotation_min: 0, souris: true, ascii_s: 60, version: 0 } } }
fn ext(p: &str) -> String { std::path::Path::new(p).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default() }
pub fn reconnu(p: &str) -> bool { let e = ext(p); VIDEOS.contains(&e.as_str()) || IMAGES.contains(&e.as_str()) || e == "hlsl" }
impl Biblio {
    pub fn lit() -> Biblio {
        let p = dossier().join("fonds.json");
        let mut b: Biblio = match crate::config::lit_fichier(&p) {
            // la bibliothèque abîmée est mise de côté, pas écrasée
            Ok(Some(s)) => serde_json::from_str(&s).unwrap_or_else(|e| { journal(&format!("fonds.json illisible, gardé sous fonds.illisible.json : {e}")); let _ = std::fs::rename(&p, p.with_file_name("fonds.illisible.json")); Biblio::default() }),
            Ok(None) => Biblio::default(),
            Err(e) => { journal(&format!("fonds.json occupé : {e}")); Biblio::default() }
        };
        // 60 images par seconde par défaut depuis la 0.11
        if b.version < 1 { b.version = 1; if b.images_s == 30 { b.images_s = 60; } }
        for (i, (c, n)) in ASCII.iter().map(|a| (a.cle, a.nom)).chain(SCENES).enumerate() { let c = format!("scene:{c}"); if !b.liste.iter().any(|f| f.chemin == c) { let i = i.min(b.liste.len()); b.liste.insert(i, Fond { chemin: c, nom: n.to_string(), ondes: false, parallaxe: false, ..Default::default() }); } }
        b
    }
    pub fn ecrit(&self) { if let Ok(s) = serde_json::to_string_pretty(self) { ecrit_atomique(&dossier().join("fonds.json"), s.as_bytes()); } }
    pub fn fond(&self, c: &str) -> Option<&Fond> { self.liste.iter().find(|f| f.chemin == c) }
    /// Ajoute un fichier, ou tout ce qui est lisible dans un dossier. Rend le premier ajouté.
    pub fn ajoute(&mut self, p: &str) -> Option<String> {
        let c = std::path::Path::new(p);
        if c.is_dir() {
            let mut l: Vec<String> = std::fs::read_dir(c).ok()?.flatten().map(|e| e.path().display().to_string()).filter(|f| reconnu(f)).collect();
            l.sort();
            let mut un = None;
            for f in l.iter().take(200) { let a = self.ajoute(f); un = un.or(a); }
            return un;
        }
        if !reconnu(p) || !c.is_file() { return None; }
        if !self.liste.iter().any(|f| f.chemin.eq_ignore_ascii_case(p)) { self.liste.push(Fond { chemin: p.into(), nom: c.file_stem()?.to_string_lossy().into(), ..Default::default() }); }
        self.liste.iter().find(|f| f.chemin.eq_ignore_ascii_case(p)).map(|f| f.chemin.clone())
    }
    /// Passe au fond suivant ou précédent, en sautant ceux qui ne se lisent pas.
    pub fn avance(&mut self, d: i32) {
        let l: Vec<&Fond> = self.liste.iter().filter(|f| f.erreur.is_empty()).collect();
        if l.is_empty() { return; }
        let i = l.iter().position(|f| f.chemin == self.choix).unwrap_or(0) as i32;
        self.choix = l[(i + d).rem_euclid(l.len() as i32) as usize].chemin.clone();
        self.par_ecran.clear();
    }
}
pub const VIG: (u32, u32) = (320, 180);
fn fichier_vignette(c: &str) -> std::path::PathBuf { let d = dossier().join("vignettes"); let _ = std::fs::create_dir_all(&d); d.join(format!("{:016x}.bgra", graine_px(c.to_lowercase().as_bytes()))) }
pub fn pose_vignette(c: &str, i: &Img) { let _ = std::fs::write(fichier_vignette(c), &i.px); }
pub fn vignette(c: &str) -> Option<Img> { let px = std::fs::read(fichier_vignette(c)).ok()?; (px.len() as u32 == VIG.0 * VIG.1 * 4).then_some(Img { w: VIG.0, h: VIG.1, px }) }

// ---- côté principal ----
pub const WM_FOND: u32 = WM_APP + 22;
pub const CLASSE: PCWSTR = w!("IlotsFond");
/// Ordres envoyés au processus des fonds.
pub const ACTIVE: usize = 1; pub const ARRETE: usize = 2; pub const SUIVANT: usize = 3; pub const PRECEDENT: usize = 4; pub const GALERIE: usize = 5; pub const ETAT: usize = 6; pub const SOURIS: usize = 7; pub const REPEINT: usize = 8; pub const DEPOSE: usize = 9; pub const REGARDE: usize = 10;
/// Envoyé chaque seconde à Îlots : pause, et images par seconde.
pub const WM_FOND_ETAT: u32 = WM_APP + 24;
/// Fichiers reçus d'Îlots, ouverts juste après avoir répondu.
static RECUS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(vec![]);
/// Processus des fonds, pour que les mesures sachent qui compter.
pub static PID: AtomicU32 = AtomicU32::new(0);
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Cout { pub cpu: f32, pub ram: u64, pub gpu: f32, pub images_s: u32, pub pause: u8 }
#[derive(Default)]
pub struct Lien { proc: HANDLE, chutes: Vec<Instant>, avant: Option<(u64, Instant)>, pub cout: Cout, attendu: bool, muet: u32, /// Il s'est bloqué : le prochain lancement, et lui seul, décode les vidéos sans la carte graphique.
    prudent: bool }
unsafe fn lui() -> Option<HWND> { FindWindowW(CLASSE, None).ok().filter(|h| !h.is_invalid()) }
pub unsafe fn envoie(o: usize) { if let Some(h) = lui() {
    // la galerie s'ouvre devant : c'est nous qui avons reçu le clic, on lui cède ce droit
    if o == GALERIE { let _ = AllowSetForegroundWindow(PID.load(Relaxed)); }
    let _ = PostMessageW(Some(h), WM_FOND, WPARAM(o), LPARAM(0)); } }
impl Lien {
    unsafe fn vivant(&self) -> bool { !self.proc.is_invalid() && WaitForSingleObject(self.proc, 0) == WAIT_TIMEOUT }
    /// Démarre le processus s'il ne tourne pas ; sinon lui passe l'ordre.
    pub unsafe fn lance(&mut self, ordre: usize, fichiers: &[String]) {
        if self.vivant() {
            if fichiers.is_empty() { envoie(ordre); return; }
            if let Some(h) = lui() { for f in fichiers { let mut u: Vec<u16> = f.encode_utf16().collect(); let d = windows::Win32::System::DataExchange::COPYDATASTRUCT { dwData: ordre, cbData: (u.len() * 2) as u32, lpData: u.as_mut_ptr() as _ }; let mut r = 0; SendMessageTimeoutW(h, WM_COPYDATA, WPARAM(0), LPARAM(&d as *const _ as isize), SMTO_ABORTIFHUNG, 1500, Some(&mut r)); } }
            return;
        }
        self.oublie();
        let Ok(e) = std::env::current_exe() else { return };
        let mut c = format!("\"{}\" --fond {} {}", e.display(), std::process::id(), ordre);
        for f in fichiers { c += &format!(" \"{f}\""); }
        let mut c: Vec<u16> = c.encode_utf16().chain([0]).collect();
        let s = STARTUPINFOW { cb: std::mem::size_of::<STARTUPINFOW>() as u32, ..Default::default() };
        let mut p = PROCESS_INFORMATION::default();
        self.muet = 0;
        if self.prudent { std::env::set_var("ILOTS_SANS_CARTE", "1"); }
        let r = CreateProcessW(None, Some(PWSTR(c.as_mut_ptr())), None, None, false, PROCESS_CREATION_FLAGS(0), None, None, &s, &mut p);
        if std::mem::take(&mut self.prudent) { std::env::remove_var("ILOTS_SANS_CARTE"); }
        match r {
            Ok(()) => { let _ = CloseHandle(p.hThread); self.proc = p.hProcess; PID.store(p.dwProcessId, Relaxed); self.attendu = true; }
            Err(e) => journal(&format!("fonds animés impossibles à lancer : {e}")),
        }
    }
    unsafe fn oublie(&mut self) { if !self.proc.is_invalid() { let _ = CloseHandle(self.proc); } self.proc = HANDLE::default(); PID.store(0, Relaxed); self.avant = None; self.cout = Cout::default(); }
    /// Il a donné signe de vie.
    pub fn nouvelles(&mut self, pause: u8, images_s: u32) { self.muet = 0; self.cout.pause = pause; self.cout.images_s = images_s; }
    pub unsafe fn arrete(&mut self) { self.attendu = false; envoie(ARRETE); }
    /// Chaque seconde. Rend false s'il vaut mieux renoncer : le processus tombe à répétition.
    pub unsafe fn veille(&mut self, voulu: bool) -> bool {
        if self.vivant() {
            self.attendu = voulu;
            let (mut a, mut b, mut k, mut u) = Default::default();
            if GetProcessTimes(self.proc, &mut a, &mut b, &mut k, &mut u).is_ok() {
                let f = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
                let n = f(k) + f(u);
                if let Some((n0, t0)) = self.avant { let nc = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f64; self.cout.cpu = ((n - n0) as f64 / 1e7 / t0.elapsed().as_secs_f64().max(0.1) / nc * 100.0) as f32; }
                self.avant = Some((n, Instant::now()));
            }
            use windows::Win32::System::ProcessStatus::*;
            let mut m = PROCESS_MEMORY_COUNTERS_EX { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
            if K32GetProcessMemoryInfo(self.proc, &mut m as *mut _ as _, m.cb).as_bool() { self.cout.ram = if m.PrivateUsage > 0 { m.PrivateUsage } else { m.WorkingSetSize } as u64; }
            self.muet += 1;
            // il ne répond plus depuis longtemps : on l'arrête, il sera relancé
            if self.muet >= 25 { self.muet = 0; journal("fonds animés : le processus ne répond plus, relance"); self.prudent = true; let _ = TerminateProcess(self.proc, 1); }
            return true;
        }
        let tombe = self.attendu && !self.proc.is_invalid();
        self.oublie();
        if !voulu { return true; }
        if tombe { self.chutes.push(Instant::now()); self.chutes.retain(|t| t.elapsed().as_secs() < 120); journal("fonds animés : arrêt imprévu, relance"); if self.chutes.len() >= 3 { self.chutes.clear(); journal("fonds animés : trop d'arrêts, désactivés"); return false; } }
        self.lance(ACTIVE, &[]);
        true
    }
}

// ---- moteur ----
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Cste { res: [f32; 2], t: f32, force: f32, souris: [f32; 4], cad: [f32; 4], reg: [f32; 4], eff: [f32; 4], teinte: [f32; 4], gouttes: [[f32; 4]; 16], queue: [[f32; 4]; 16] }
/// Fond ASCII d'un écran : la scène à un point par caractère, deux passes de halo, et les glyphes à la taille exacte.
struct Grille { sim: Tex, a: Tex, b: Tex, glyphes: Tex, w: u32, h: u32, taille: f32, fait: [f32; 3] }
const RELANCE: &str = "relance";
#[derive(Default)]
pub struct Tampon { scene: Option<Tex>, grille: Option<Grille> }
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CsteA { grid: [f32; 2], aspect: f32, t: f32, n: f32, i: f32, halo: f32, cols: f32, c: [[f32; 4]; 3], teinte: [f32; 4], res: [f32; 2], dir: [f32; 2], premier: f32, vide: [f32; 3] }
struct Tex { srv: ID3D11ShaderResourceView, tex: ID3D11Texture2D, w: u32, h: u32, cible: std::cell::OnceCell<ID3D11RenderTargetView> }
enum Genre {
    Scene(ID3D11PixelShader),
    Ascii(ID3D11PixelShader, &'static Ascii),
    Image,
    Gif(Gif),
    Video { m: IMFMediaEngine, evt: Rc<Evt>, _n: IMFMediaEngineNotify },
}
struct Evt { /// Dernière image reçue (temps réel de la source), et image en mémoire quand la carte graphique ne décode pas.
    vue: std::cell::Cell<f64>, instant: std::cell::Cell<f64>, bmp: Option<RefCell<Option<IWICBitmap>>>, ne: Instant, muet: bool, fin: std::cell::Cell<Option<Instant>>, pret: std::cell::Cell<bool>, erreur: std::cell::Cell<u32> }
pub struct Source { pub chemin: String, g: Genre, tex: Option<Tex>, arretee: bool, t: f64, /// Temps réel écoulé, dernière image ASCII comptée, et instant qu'elle montre.
    mur: f64, pas: f64, fige: f64, neuve: bool, vit: f32, vol: f32, vue: bool }
/// Sans cet arrêt explicite, Windows garde le décodeur et ses images en mémoire.
impl Drop for Source { fn drop(&mut self) { if let Genre::Video { m, .. } = &self.g { unsafe { let _ = m.Shutdown(); } } } }
struct Gif { d: IWICBitmapDecoder, w: IWICImagingFactory, n: u32, i: u32, toile: Vec<u8>, sauve: Vec<u8>, larg: u32, haut: u32, reste: f64, jete: (u32, [u32; 4]) }

#[implement(IMFMediaEngineNotify)]
struct Ecoute { file: std::sync::Arc<std::sync::Mutex<Vec<(u32, u32)>>> }
impl IMFMediaEngineNotify_Impl for Ecoute_Impl { fn EventNotify(&self, e: u32, a: usize, _b: u32) -> Result<()> { if e == MF_MEDIA_ENGINE_EVENT_ERROR.0 as u32 || e == MF_MEDIA_ENGINE_EVENT_ENDED.0 as u32 || e == MF_MEDIA_ENGINE_EVENT_CANPLAY.0 as u32 || e == MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA.0 as u32 { self.file.lock().unwrap().push((e, a as u32)); } Ok(()) } }

pub struct Moteur {
    d: ID3D11Device, c: ID3D11DeviceContext, vs: ID3D11VertexShader, fin: ID3D11PixelShader, cb: ID3D11Buffer, cba: ID3D11Buffer, flou: ID3D11PixelShader, ecrit: ID3D11PixelShader, ech: ID3D11SamplerState,
    mgr: Option<IMFDXGIDeviceManager>, wic: IWICImagingFactory, /// Ouvrir les vidéos sans leur son.
    pub muet: bool, pub ascii_s: u32, /// Plus grand écran, en pixels.
    ecran: (u32, u32), /// Vidéos qui se figent avec la carte graphique : décodées par le processeur.
    sans_carte: Vec<String>, gels: Vec<(String, Instant)>, files: Vec<(String, std::sync::Arc<std::sync::Mutex<Vec<(u32, u32)>>>)>,
}
/// Compilation gardée sur le disque : les grosses scènes demandent quelques secondes la première fois.
unsafe fn compile_garde(code: &str, entree: PCSTR, cible: PCSTR) -> std::result::Result<Vec<u8>, String> {
    let d = dossier().join("cache");
    let _ = std::fs::create_dir_all(&d);
    let f = d.join(format!("{:016x}.cso", graine_px(code.as_bytes())));
    if let Ok(b) = std::fs::read(&f) { if b.starts_with(b"DXBC") { return Ok(b); } }
    // sans la rigueur demandée ici, le compilateur arrondit et les enseignes du « Néon » changent de couleur
    let b = compile(code, entree, cible, D3DCOMPILE_OPTIMIZATION_LEVEL1 | D3DCOMPILE_IEEE_STRICTNESS)?;
    ecrit_atomique(&f, &b);
    Ok(b)
}
unsafe fn compile(code: &str, entree: PCSTR, cible: PCSTR, niveau: u32) -> std::result::Result<Vec<u8>, String> {
    let (mut o, mut e) = (None, None);
    let r = D3DCompile(code.as_ptr() as _, code.len(), None, None, None, entree, cible, niveau, 0, &mut o, Some(&mut e));
    if let (Ok(()), Some(b)) = (&r, &o) { return Ok(std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()).to_vec()); }
    Err(e.map(|b| String::from_utf8_lossy(std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize())).trim_end_matches('\0').trim().to_string()).unwrap_or_else(|| format!("{r:?}")))
}
const BASE: &str = include_str!("fond.hlsl");
/// Habillage d'un fond écrit en HLSL : il ne fournit que `float3 fond(uv, p, t, m)`.
fn habille(corps: &str) -> String { format!("{BASE}\n#line 1\n{corps}\nfloat4 ps(V v) : SV_Target {{ float r = res.x / res.y; return float4(max(fond(v.uv, float2(v.uv.x * r, v.uv.y), t, float2(souris.x * r, souris.y)), 0) + (hach(v.pos.xy) - 0.5) / 255, 1); }}") }
fn code_scene(n: &str) -> Option<&'static str> { morceau(include_str!("fond_scenes.hlsl"), n) }
const ASCII_BASE: &str = include_str!("ascii_base.hlsl");
fn code_ascii(n: &str) -> Option<String> { let s = include_str!("ascii.hlsl"); Some(format!("{ASCII_BASE}\n{}\n{}\nfloat4 ps(E e) : SV_Target {{ ici = e.pos.xy; o = 0; dessin(); return o; }}", morceau(s, "commun")?, morceau(s, n)?)) }
static GLYPHES: &[u8] = include_bytes!("glyphes.a8");
const NB_GLYPHES: usize = 28;
fn morceau(s: &'static str, n: &str) -> Option<&'static str> { let a = s.find(&format!("//@{n}\n"))? + n.len() + 4; let f = s[a..].find("//@").map(|x| a + x).unwrap_or(s.len()); Some(&s[a..f]) }

/// Portable à deux cartes graphiques : la plus sobre suffit, et l'autre peut rester endormie.
unsafe fn econome() -> Option<IDXGIAdapter> {
    let mut s = windows::Win32::System::Power::SYSTEM_POWER_STATUS::default();
    let _ = windows::Win32::System::Power::GetSystemPowerStatus(&mut s);
    if s.BatteryFlag & 128 != 0 || s.BatteryFlag == 255 { return None; }
    let f: IDXGIFactory6 = CreateDXGIFactory1().ok()?;
    let a: IDXGIAdapter1 = f.EnumAdapterByGpuPreference(0, DXGI_GPU_PREFERENCE_MINIMUM_POWER).ok()?;
    let d = a.GetDesc1().ok()?;
    if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 { return None; }
    journal(&format!("fonds animés : carte graphique « {} »", wz(&d.Description)));
    a.cast().ok()
}
impl Moteur {
    pub unsafe fn new() -> Result<Moteur> {
        let _ = MFStartup(MF_VERSION, MFSTARTUP_FULL);
        let (mut d, mut c) = (None, None);
        let nv = [D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_10_0];
        let eco = econome();
        let essaie = |t, f, d: &mut Option<ID3D11Device>, c: &mut Option<ID3D11DeviceContext>| D3D11CreateDevice(if t == D3D_DRIVER_TYPE_UNKNOWN { eco.as_ref() } else { None }, t, HMODULE::default(), f, Some(&nv), D3D11_SDK_VERSION, Some(d), None, Some(c));
        if eco.is_some() { let _ = essaie(D3D_DRIVER_TYPE_UNKNOWN, D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT, &mut d, &mut c); }
        if d.is_none() { essaie(D3D_DRIVER_TYPE_HARDWARE, D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT, &mut d, &mut c)
            .or_else(|_| essaie(D3D_DRIVER_TYPE_HARDWARE, D3D11_CREATE_DEVICE_BGRA_SUPPORT, &mut d, &mut c)).or_else(|_| essaie(D3D_DRIVER_TYPE_WARP, D3D11_CREATE_DEVICE_BGRA_SUPPORT, &mut d, &mut c))?; }
        let (d, c) = (d.unwrap(), c.unwrap());
        // Media Foundation décode depuis ses propres fils : sans cette protection, les vidéos se figent.
        // L'interface de Direct3D 10 se demande à la carte, celle de Direct3D 11 au contexte.
        let a = d.cast::<windows::Win32::Graphics::Direct3D10::ID3D10Multithread>().map(|m| { let _ = m.SetMultithreadProtected(true); }).is_ok();
        let b = c.cast::<ID3D11Multithread>().map(|m| { let _ = m.SetMultithreadProtected(true); }).is_ok();
        if !a && !b { journal("fonds animés : protection entre fils indisponible"); }
        if let Ok(x) = d.cast::<IDXGIDevice1>() { let _ = x.SetMaximumFrameLatency(1); }
        // après un blocage, les vidéos se décodent sans la carte graphique
        let mgr = if std::env::var_os("ILOTS_SANS_CARTE").is_some() { None } else { (|| -> Result<IMFDXGIDeviceManager> { let (mut j, mut m) = (0, None); MFCreateDXGIDeviceManager(&mut j, &mut m)?; let m = m.ok_or_else(Error::empty)?; m.ResetDevice(&d, j)?; Ok(m) })().ok() };
        let err = |e: String| Error::new(E_FAIL, e);
        let v = compile(BASE, s!("vs"), s!("vs_4_0"), D3DCOMPILE_OPTIMIZATION_LEVEL3).map_err(err)?;
        let f = compile(&format!("{BASE}\n{}", include_str!("fond_final.hlsl")), s!("ps"), s!("ps_4_0"), D3DCOMPILE_OPTIMIZATION_LEVEL3).map_err(err)?;
        let fa = format!("{ASCII_BASE}\n{}", include_str!("ascii_fin.hlsl"));
        let (mut flou, mut ecrit, mut cba) = (None, None, None);
        d.CreatePixelShader(&compile(&fa, s!("flou"), s!("ps_4_0"), D3DCOMPILE_OPTIMIZATION_LEVEL3).map_err(err)?, None, Some(&mut flou))?;
        d.CreatePixelShader(&compile(&fa, s!("fin"), s!("ps_4_0"), D3DCOMPILE_OPTIMIZATION_LEVEL3).map_err(err)?, None, Some(&mut ecrit))?;
        d.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: std::mem::size_of::<CsteA>() as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() }, None, Some(&mut cba))?;
        let (mut vs, mut fin, mut cb, mut ech) = (None, None, None, None);
        d.CreateVertexShader(&v, None, Some(&mut vs))?;
        d.CreatePixelShader(&f, None, Some(&mut fin))?;
        d.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: std::mem::size_of::<Cste>() as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() }, None, Some(&mut cb))?;
        d.CreateSamplerState(&D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR, AddressU: D3D11_TEXTURE_ADDRESS_CLAMP, AddressV: D3D11_TEXTURE_ADDRESS_CLAMP, AddressW: D3D11_TEXTURE_ADDRESS_CLAMP, MaxLOD: f32::MAX, ..Default::default() }, Some(&mut ech))?;
        Ok(Moteur { vs: vs.unwrap(), fin: fin.unwrap(), cb: cb.unwrap(), cba: cba.unwrap(), flou: flou.unwrap(), ecrit: ecrit.unwrap(), ech: ech.unwrap(), mgr, wic: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?, d, c, muet: true, ascii_s: 60, ecran: (3840, 2160), sans_carte: vec![], gels: vec![], files: vec![] })
    }
    unsafe fn texture(&self, w: u32, h: u32, px: Option<&[u8]>) -> Result<Tex> {
        let de = D3D11_TEXTURE2D_DESC { Width: w, Height: h, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT, BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32, ..Default::default() };
        let (mut t, mut s) = (None, None);
        let i = px.map(|p| D3D11_SUBRESOURCE_DATA { pSysMem: p.as_ptr() as _, SysMemPitch: w * 4, SysMemSlicePitch: 0 });
        self.d.CreateTexture2D(&de, i.as_ref().map(|i| i as *const _), Some(&mut t))?;
        let t = t.unwrap();
        self.d.CreateShaderResourceView(&t, None, Some(&mut s))?;
        Ok(Tex { srv: s.unwrap(), tex: t, w, h, cible: Default::default() })
    }
    pub unsafe fn ouvre(&mut self, f: &Fond) -> std::result::Result<Source, String> {
        let s = |g, tex| Source { chemin: f.chemin.clone(), g, tex, arretee: false, t: 0.0, mur: 0.0, pas: -1.0, fige: 0.0, neuve: true, vit: -1.0, vol: -1.0, vue: false };
        let e = ext(&f.chemin);
        if let Some(a) = f.ascii() {
            let mut p = None;
            // déjà compilé dans l'exe ; `ascii.hlsl` ne sert que si la carte graphique refuse cette version, ou pour la refaire
            if std::env::var_os("ILOTS_COMPILE").is_some() || self.d.CreatePixelShader(a.pret, None, Some(&mut p)).is_err() {
                let b = compile_garde(&code_ascii(a.cle).ok_or("scène inconnue")?, s!("ps"), s!("ps_4_0")).map_err(|e| { journal(&format!("fond « {} » : {e}", f.nom)); "Cette scène ne se compile pas sur ce PC".to_string() })?;
                self.d.CreatePixelShader(&b, None, Some(&mut p)).map_err(|e| e.message())?;
            }
            return Ok(s(Genre::Ascii(p.unwrap(), a), None));
        }
        if f.scene().is_some() || e == "hlsl" {
            let code = match f.scene() { Some(n) => code_scene(n).ok_or("scène inconnue")?.to_string(), None => std::fs::read_to_string(&f.chemin).map_err(|_| "Fichier introuvable")? };
            let b = compile(&habille(&code), s!("ps"), s!("ps_4_0"), D3DCOMPILE_OPTIMIZATION_LEVEL3).map_err(|e| { journal(&format!("fond « {} » : {e}", f.nom)); format!("Erreur HLSL : {}", e.lines().next().unwrap_or("")) })?;
            let mut p = None;
            self.d.CreatePixelShader(&b, None, Some(&mut p)).map_err(|e| e.message())?;
            return Ok(s(Genre::Scene(p.unwrap()), None));
        }
        if !std::path::Path::new(&f.chemin).exists() { return Err("Fichier introuvable".into()); }
        if IMAGES.contains(&e.as_str()) {
            let r = (|| -> Result<Source> {
                let d = self.wic.CreateDecoderFromFilename(&HSTRING::from(&f.chemin), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
                let n = d.GetFrameCount()?;
                if e == "gif" && n > 1 {
                    let mut g = Gif::new(d, self.wic.clone(), n)?;
                    g.avance()?;
                    let t = self.texture(g.larg, g.haut, Some(&g.toile))?;
                    return Ok(s(Genre::Gif(g), Some(t)));
                }
                let (w, h, px) = pixels(&self.wic, &d.GetFrame(0)?.cast()?, 4096)?;
                Ok(s(Genre::Image, Some(self.texture(w, h, Some(&px))?)))
            })();
            return r.map_err(|x| { journal(&format!("image illisible {} : {x}", f.chemin)); "Image illisible par Windows".into() });
        }
        let file = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
        let r = (|| -> Result<Source> {
            let n: IMFMediaEngineNotify = Ecoute { file: file.clone() }.into();
            let mut a = None;
            MFCreateAttributes(&mut a, 3)?;
            let a = a.unwrap();
            a.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &n)?;
            let sans = self.mgr.is_none() || self.sans_carte.contains(&f.chemin);
            if let Some(m) = self.mgr.as_ref().filter(|_| !sans) { a.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, m)?; }
            a.SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32)?;
            let u: IMFMediaEngineClassFactory = CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
            // son coupé : la piste audio n'est même pas décodée
            let m = u.CreateInstance(if self.muet { MF_MEDIA_ENGINE_FORCEMUTE.0 as u32 } else { 0 }, &a)?;
            let _ = m.SetLoop(true);
            let _ = m.SetMuted(true);
            let _ = m.SetAutoPlay(true);
            m.SetSource(&BSTR::from(&f.chemin))?;
            let _ = m.Load();
            let evt = Rc::new(Evt { vue: Default::default(), instant: std::cell::Cell::new(-1.0), bmp: sans.then(Default::default), ne: Instant::now(), muet: self.muet, fin: Default::default(), pret: Default::default(), erreur: Default::default() });
            Ok(s(Genre::Video { m, evt, _n: n }, None))
        })();
        let r = r.map_err(|x| { journal(&format!("vidéo illisible {} : {x}", f.chemin)); "Lecture vidéo indisponible sur ce PC".to_string() })?;
        self.files.retain(|x| x.0 != f.chemin);
        self.files.push((f.chemin.clone(), file));
        Ok(r)
    }
    /// Fait vivre une source : vrai s'il y a une nouvelle image à montrer.
    pub unsafe fn anime(&mut self, s: &mut Source, f: &Fond, dt: f64, volume: f32) -> std::result::Result<bool, String> {
        let vit = f.vitesse.clamp(0.1, 4.0);
        s.t += dt * vit as f64;
        s.mur += dt;
        let premiere = std::mem::take(&mut s.neuve);
        match &mut s.g {
            Genre::Scene(_) => Ok(true),
            // entre deux images voulues, rien n'est recalculé
            Genre::Ascii(..) => { let n = (s.mur * self.ascii_s as f64).floor(); let v = premiere || n != s.pas || self.ascii_s as f64 * dt >= 0.9; s.pas = n; if v { s.fige = s.t; } Ok(v) }
            Genre::Image => Ok(premiere),
            Genre::Gif(g) => {
                g.reste -= dt * vit as f64;
                if g.reste > 0.0 { return Ok(premiere); }
                g.avance().map_err(|_| "GIF abîmé".to_string())?;
                if let Some(t) = &s.tex { self.c.UpdateSubresource(&t.tex, 0, None, g.toile.as_ptr() as _, g.larg * 4, 0); }
                Ok(true)
            }
            Genre::Video { m, evt, .. } => {
                if let Some((_, q)) = self.files.iter().find(|x| x.0 == s.chemin) { for (e, a) in q.lock().unwrap().drain(..) { if e == MF_MEDIA_ENGINE_EVENT_ERROR.0 as u32 { evt.erreur.set(a.max(1)); } else if e == MF_MEDIA_ENGINE_EVENT_ENDED.0 as u32 { evt.fin.set(Some(Instant::now())); let _ = m.SetCurrentTime(0.0); let _ = m.Play(); } else { if !evt.pret.replace(true) && !s.arretee { let _ = m.Play(); } } } }
                match evt.erreur.get() { 0 => {} 1 | 2 => return Err("Lecture interrompue".into()), 3 => return Err("Vidéo abîmée ou codec absent".into()), _ => return Err("Format non lu : codec à installer depuis le Microsoft Store".into()) }
                // le son vient d'être demandé, ou coupé : il se choisit à l'ouverture
                if evt.muet != (volume <= 0.0) { return Err(RELANCE.into()); }
                if s.tex.is_none() && !s.arretee && evt.ne.elapsed().as_secs() >= 20 { return Err("Cette vidéo ne démarre pas".into()); }
                if !evt.pret.get() { return Ok(false); }
                if s.vit != vit { s.vit = vit; let _ = m.SetPlaybackRate(vit as f64); }
                if s.vol != volume { s.vol = volume; let _ = m.SetMuted(volume <= 0.0); let _ = m.SetVolume(volume as f64); }
                let mut pts = 0;
                // S_FALSE : pas de nouvelle image, et la fonction de la bibliothèque le confond avec un succès
                if (Interface::vtable(&*m).OnVideoStreamTick)(m.as_raw(), &mut pts) != S_OK || (s.mur > 3.0 && evt.bmp.is_none() && std::env::var_os("ILOTS_ESSAI_FIGE").is_some()) {
                    // finie et restée figée : la boucle de Windows n'a pas pris, on rouvre
                    if evt.fin.get().map(|t| t.elapsed().as_millis() > 700).unwrap_or(false) { return Err(RELANCE.into()); }
                    // une vidéo qui joue donne une image au moins toutes les quelques secondes
                    let t = s.mur - evt.vue.get();
                    // le temps avance encore : sans doute une image fixe dans la vidéo, on patiente davantage
                    if s.tex.is_some() && (t >= 12.0 || (t >= 4.0 && (m.GetCurrentTime() - evt.instant.replace(m.GetCurrentTime())).abs() < 0.001)) {
                        let rapide = evt.bmp.is_none();
                        // un gel isolé (réveil, pilote) ne condamne pas la carte graphique ; deux en cinq minutes, si
                        let recidive = self.gels.iter().any(|g| g.0 == s.chemin && g.1.elapsed().as_secs() < 300);
                        self.gels.retain(|g| g.0 != s.chemin); self.gels.push((s.chemin.clone(), Instant::now()));
                        journal(&format!("vidéo figée à {:.1} s sur {:.1} (prête {}, réseau {}, en pause {}, finie {}) : relance {}", m.GetCurrentTime(), m.GetDuration(), m.GetReadyState(), m.GetNetworkState(), m.IsPaused().as_bool(), m.IsEnded().as_bool(), if !rapide { "abandonnée" } else if recidive { "sans la carte graphique" } else { "simple" }));
                        if !rapide { return Err("Cette vidéo se fige sur ce PC".into()); }
                        if recidive && !self.sans_carte.contains(&s.chemin) { self.sans_carte.push(s.chemin.clone()); }
                        return Err(RELANCE.into());
                    }
                    return Ok(premiere && s.tex.is_some());
                }
                evt.fin.set(None);
                evt.vue.set(s.mur);
                if s.tex.is_none() {
                    let (mut w, mut h) = (0, 0);
                    m.GetNativeVideoSize(Some(&mut w), Some(&mut h)).map_err(|e| e.message())?;
                    if w == 0 || h == 0 { return Err("Ce fichier ne contient pas d'image".into()); }
                    // plus grande que l'écran, elle n'apporte rien et coûte à chaque image
                    let (sw, sh) = if evt.bmp.is_some() { (1920, 1080) } else { self.ecran };
                    let k = (sw as f32 / w as f32).max(sh as f32 / h as f32).min(1.0);
                    journal(&format!("vidéo {w}×{h}, {:.1} s, décodée par {}", m.GetDuration(), if evt.bmp.is_some() { "le processeur" } else { "la carte graphique" }));
                    s.tex = Some(self.texture((w as f32 * k) as u32, (h as f32 * k) as u32, None).map_err(|e| e.message())?);
                }
                let t = s.tex.as_ref().unwrap();
                let rc = RECT { left: 0, top: 0, right: t.w as i32, bottom: t.h as i32 };
                (|| -> Result<()> {
                    let Some(b) = &evt.bmp else { return m.TransferVideoFrame(&t.tex, None, &rc, None) };
                    // sans la carte graphique, Windows ne sait copier que vers une image en mémoire
                    let mut b = b.borrow_mut();
                    if b.is_none() { *b = Some(self.wic.CreateBitmap(t.w, t.h, &GUID_WICPixelFormat32bppBGR, WICBitmapCacheOnLoad)?); }
                    let b = b.as_ref().unwrap();
                    if m.TransferVideoFrame(b, None, &rc, None).is_err() { return m.TransferVideoFrame(&t.tex, None, &rc, None); }
                    let v = b.Lock(&WICRect { X: 0, Y: 0, Width: t.w as i32, Height: t.h as i32 }, WICBitmapLockRead.0 as u32)?;
                    let (mut n, mut p) = (0, std::ptr::null_mut());
                    v.GetDataPointer(&mut n, &mut p)?;
                    self.c.UpdateSubresource(&t.tex, 0, None, p as _, v.GetStride()?, 0);
                    Ok(())
                })().map_err(|e| { journal(&format!("image vidéo : {e}")); "La carte graphique refuse cette vidéo".to_string() })?;
                Ok(true)
            }
        }
    }
    pub unsafe fn pause(&self, s: &mut Source, p: bool) {
        if s.arretee == p { return; }
        s.arretee = p;
        if let Genre::Video { evt, .. } = &s.g { evt.vue.set(s.mur); }
        if let Genre::Video { m, .. } = &s.g { let _ = if p { m.Pause() } else { m.Play() }; }
        s.neuve = true;
    }
    unsafe fn passe(&self, cible: &ID3D11RenderTargetView, w: u32, h: u32, ps: &ID3D11PixelShader, srv: &[&ID3D11ShaderResourceView], k: &Cste) {
        self.c.UpdateSubresource(&self.cb, 0, None, k as *const _ as _, 0, 0);
        self.c.PSSetShaderResources(0, Some(&[None, None, None]));
        self.c.OMSetRenderTargets(Some(&[Some(cible.clone())]), None);
        self.c.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: w as f32, Height: h as f32, MaxDepth: 1.0, ..Default::default() }]));
        self.c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        self.c.VSSetShader(&self.vs, None);
        self.c.PSSetShader(ps, None);
        self.c.PSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
        self.c.PSSetSamplers(0, Some(&[Some(self.ech.clone())]));
        if !srv.is_empty() { let v: Vec<_> = srv.iter().map(|s| Some((*s).clone())).collect(); self.c.PSSetShaderResources(0, Some(&v)); }
        self.c.Draw(3, 0);
    }
    /// Les glyphes réduits à la taille d'une case, par moyenne : nets et sans bavure.
    unsafe fn glyphes(&self, cw: f32, ch: f32) -> Result<Tex> {
        let (sw, sh) = (40usize, 60usize);
        let (w, h) = ((cw.round() as usize).max(1), (ch.round() as usize).max(1));
        let tour = sw * NB_GLYPHES;
        let mut px = vec![0u8; w * NB_GLYPHES * h * 4];
        for y in 0..h { for x in 0..w * NB_GLYPHES {
            let (x0, x1) = (x as f32 * sw as f32 / w as f32, (x + 1) as f32 * sw as f32 / w as f32);
            let (y0, y1) = (y as f32 * sh as f32 / h as f32, (y + 1) as f32 * sh as f32 / h as f32);
            let (mut s, mut p) = (0.0, 0.0);
            for j in y0 as usize..(y1.ceil() as usize).min(sh) { for i in x0 as usize..(x1.ceil() as usize).min(tour) {
                let k = ((i + 1) as f32).min(x1) - (i as f32).max(x0); let l = ((j + 1) as f32).min(y1) - (j as f32).max(y0);
                s += GLYPHES[j * tour + i] as f32 * k * l; p += k * l;
            } }
            let v = (s / p.max(1e-4)).round() as u8;
            let q = (y * w * NB_GLYPHES + x) * 4;
            px[q..q + 4].copy_from_slice(&[v, v, v, 255]);
        } }
        self.texture((w * NB_GLYPHES) as u32, h as u32, Some(&px))
    }
    /// Vue de rendu d'une texture, créée une seule fois.
    unsafe fn vue(&self, t: &Tex) -> Result<ID3D11RenderTargetView> { if let Some(v) = t.cible.get() { return Ok(v.clone()); } let v = self.rtv(&t.tex)?; let _ = t.cible.set(v.clone()); Ok(v) }
    unsafe fn rtv(&self, t: &ID3D11Texture2D) -> Result<ID3D11RenderTargetView> { let mut r = None; self.d.CreateRenderTargetView(t, None, Some(&mut r))?; Ok(r.unwrap()) }
    /// Dessine un fond dans une cible de w × h. Rend false s'il n'y a encore rien à montrer.
    unsafe fn dessine(&self, s: &Source, f: &Fond, cible: &ID3D11RenderTargetView, tampon: &mut Tampon, w: u32, h: u32, so: &Souris, o: (f32, f32)) -> Result<bool> {
        let mut k = Cste { res: [w as f32, h as f32], t: (s.t % 36000.0) as f32, force: f.force, ..Default::default() };
        k.souris = [so.x, so.y, so.la, 0.0];
        // seuls comptent les effets qui bougent en ce moment : au repos, on dessine droit dans la fenêtre
        let eff = [f.parallaxe, f.ondes && so.gouttes.iter().any(|g| g[3] > 0.0), f.halo && so.la > 0.003, f.trainee && so.queue.iter().any(|x| x[2] > 0.0 && x[2] < 1.0)];
        let nu = !eff.contains(&true) && f.lumiere == 1.0 && f.saturation == 1.0 && f.flou == 0.0;
        let te = TEINTES[f.teinte.min(TEINTES.len() - 1)];
        k.teinte = [te[0], te[1], te[2], 1.0];
        let (srv, sw, sh) = match &s.g {
            Genre::Ascii(ps, a) => {
                let taille = f.taille.clamp(0.5, 2.5);
                if tampon.scene.as_ref().map(|t| (t.w, t.h) != (w, h)).unwrap_or(true) { tampon.scene = Some(self.texture(w, h, None)?); tampon.grille = None; }
                if tampon.grille.as_ref().map(|g| g.taille != taille).unwrap_or(true) {
                    let gh = (90.0 / taille).round().max(8.0);
                    let gw = (w as f32 / (h as f32 / gh * 2.0 / 3.0)).round().max(8.0);
                    tampon.grille = Some(Grille { sim: self.texture(gw as u32, gh as u32, None)?, a: self.texture(gw as u32, gh as u32, None)?, b: self.texture(gw as u32, gh as u32, None)?, glyphes: self.glyphes(w as f32 / gw, h as f32 / gh)?, w: gw as u32, h: gh as u32, taille, fait: [-1.0; 3] });
                }
                let (g, t) = (tampon.grille.as_mut().unwrap(), tampon.scene.as_ref().unwrap());
                let instant = if s.pas >= 0.0 { s.fige } else { s.t };
                // aucun effet ni réglage par-dessus : on écrit droit dans la fenêtre, une passe plein écran de moins
                let direct = nu;
                let c4 = |c: [f32; 3]| [c[0], c[1], c[2], 1.0];
                let te = TEINTES[f.teinte.min(TEINTES.len() - 1)];
                let mut q = CsteA { grid: [g.w as f32, g.h as f32], aspect: w as f32 / h as f32, t: ((instant + 20.0) % 240.0) as f32, n: 30.0, i: f.intensite, halo: a.halo, cols: NB_GLYPHES as f32, c: a.c.map(c4), teinte: [te[0], te[1], te[2], if f.teinte > 0 { 1.0 } else { 0.0 }], res: [w as f32, h as f32], dir: [1.0, 0.0], premier: 1.0, vide: [0.0; 3] };
                self.c.PSSetConstantBuffers(1, Some(&[Some(self.cba.clone())]));
                let cle = [q.t, f.intensite, f.teinte as f32];
                let refait = g.fait != cle;
                g.fait = if direct { [-1.0; 3] } else { cle };
                if refait {
                self.c.UpdateSubresource(&self.cba, 0, None, &q as *const _ as _, 0, 0);
                self.passe(&self.vue(&g.sim)?, g.w, g.h, ps, &[], &k);
                self.passe(&self.vue(&g.a)?, g.w, g.h, &self.flou, &[&g.sim.srv], &k);
                q.dir = [0.0, 0.7]; q.premier = 0.0;
                self.c.UpdateSubresource(&self.cba, 0, None, &q as *const _ as _, 0, 0);
                self.passe(&self.vue(&g.b)?, g.w, g.h, &self.flou, &[&g.a.srv], &k);
                if direct { self.passe(cible, w, h, &self.ecrit, &[&g.sim.srv, &g.b.srv, &g.glyphes.srv], &k); self.c.PSSetShaderResources(0, Some(&[None, None, None])); return Ok(true); }
                self.passe(&self.vue(t)?, w, h, &self.ecrit, &[&g.sim.srv, &g.b.srv, &g.glyphes.srv], &k);
                }
                (&t.srv, w, h)
            }
            Genre::Scene(ps) => {
                // les scènes douces se calculent plus petit : invisible à l'œil, trois fois moins de travail
                let q = if matches!(f.scene(), Some("encre")) { 0.5 } else { 1.0 };
                if nu && q == 1.0 { self.passe(cible, w, h, ps, &[], &k); return Ok(true); }
                let (tw, th) = (((w as f32 * q) as u32).max(16), ((h as f32 * q) as u32).max(16));
                if tampon.scene.as_ref().map(|t| (t.w, t.h) != (tw, th)).unwrap_or(true) { tampon.scene = Some(self.texture(tw, th, None)?); }
                let t = tampon.scene.as_ref().unwrap();
                k.res = [tw as f32, th as f32];
                self.passe(&self.vue(t)?, tw, th, ps, &[], &k);
                k.res = [w as f32, h as f32];
                (&t.srv, tw, th)
            }
            _ => match &s.tex { Some(t) => (&t.srv, t.w, t.h), None => return Ok(false) },
        };
        let (ie, ii) = (w as f32 / h as f32, sw as f32 / sh as f32);
        let (a, b) = if ii > ie { (ie / ii, 1.0) } else { (1.0, ii / ie) };
        k.cad = match f.cadrage.as_str() { "etirer" => [1.0, 1.0, 0.0, 0.0], "ajuster" => [1.0 / b, 1.0 / a, 0.0, 0.0], _ => [a, b, 0.0, 0.0] };
        let q = |v: bool| if v { 1.0 } else { 0.0 };
        k.reg = [f.lumiere, f.saturation, f.flou, q(f.cadrage == "ajuster")];
        // un effet au repos ne coûte rien : sans goutte vivante, chaque pixel n'a pas à en parcourir seize
        k.eff = eff.map(q);
        for (d, g) in k.gouttes.iter_mut().zip(&so.gouttes) { *d = [g[0] - o.0, g[1] - o.1, g[2], g[3]]; }
        for (d, g) in k.queue.iter_mut().zip(&so.queue) { *d = [g[0] - o.0, g[1] - o.1, g[2], 0.0]; }
        self.passe(cible, w, h, &self.fin, &[srv], &k);
        self.c.PSSetShaderResources(0, Some(&[None]));
        Ok(true)
    }
    /// Rendu hors écran, relu en mémoire : vignettes et essais.
    pub unsafe fn cliche(&self, s: &Source, f: &Fond, w: u32, h: u32, so: &Souris) -> Result<Vec<u8>> {
        let t = self.texture(w, h, None)?;
        if !self.dessine(s, f, &self.rtv(&t.tex)?, &mut Tampon::default(), w, h, so, (0.0, 0.0))? { return Err(Error::empty()); }
        let mut l = None;
        self.d.CreateTexture2D(&D3D11_TEXTURE2D_DESC { Width: w, Height: h, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_STAGING, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, ..Default::default() }, None, Some(&mut l))?;
        let l = l.unwrap();
        self.c.CopyResource(&l, &t.tex);
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        self.c.Map(&l, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
        let mut px = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h { px.extend_from_slice(std::slice::from_raw_parts((m.pData as *const u8).add((y * m.RowPitch) as usize), (w * 4) as usize)); }
        self.c.Unmap(&l, 0);
        for p in px.chunks_exact_mut(4) { p[3] = 255; }
        Ok(px)
    }
    /// Vignette de la galerie. Les vidéos passent par l'Explorateur, qui en a souvent déjà une.
    pub unsafe fn fabrique_vignette(&mut self, f: &Fond) {
        if fichier_vignette(&f.chemin).exists() { return; }
        // toutes prêtes : pas la peine de compiler six scènes pour ouvrir la galerie
        if let Some(a) = f.ascii() {
            let r = (|| -> Result<Vec<u8>> { let s = self.wic.CreateStream()?; s.InitializeFromMemory(a.vignette)?; let d = self.wic.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?; Ok(pixels(&self.wic, &d.GetFrame(0)?.cast()?, 4096)?.2) })();
            if let Ok(p) = r { let _ = std::fs::write(fichier_vignette(&f.chemin), p); }
            return;
        }
        let px = if VIDEOS.contains(&ext(&f.chemin).as_str()) { apercu_explorateur(&f.chemin) } else {
            let f = Fond { parallaxe: false, ondes: false, ..f.clone() };
            self.ouvre(&f).ok().and_then(|mut s| { s.t = 21.0; self.cliche(&s, &f, VIG.0, VIG.1, &Souris { x: 0.62, y: 0.45, ..Default::default() }).ok() })
        };
        if let Some(p) = px { let _ = std::fs::write(fichier_vignette(&f.chemin), p); }
    }
}
unsafe fn apercu_explorateur(p: &str) -> Option<Vec<u8>> {
    use windows::Win32::UI::Shell::*;
    let i: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(p), None).ok()?;
    let b = i.GetImage(SIZE { cx: VIG.0 as i32, cy: VIG.1 as i32 }, SIIGBF_THUMBNAILONLY | SIIGBF_RESIZETOFIT).ok()?;
    let mut o = BITMAP::default();
    GetObjectW(b.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut o as *mut _ as _));
    let (w, h) = (o.bmWidth, o.bmHeight);
    let mut px = vec![0u8; (w * h * 4).max(0) as usize];
    let mut bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    let dc = GetDC(None);
    let n = GetDIBits(dc, b, 0, h as u32, Some(px.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
    ReleaseDC(None, dc);
    let _ = DeleteObject(b.into());
    if n == 0 || w < 8 || h < 8 { return None; }
    // recadrée pour remplir la vignette
    let (vw, vh) = (VIG.0 as f32, VIG.1 as f32);
    let k = (vw / w as f32).max(vh / h as f32);
    let mut s = Vec::with_capacity((VIG.0 * VIG.1 * 4) as usize);
    for y in 0..VIG.1 { for x in 0..VIG.0 {
        let sx = (((x as f32 + 0.5 - vw / 2.0) / k + w as f32 / 2.0) as i32).clamp(0, w - 1);
        let sy = (((y as f32 + 0.5 - vh / 2.0) / k + h as f32 / 2.0) as i32).clamp(0, h - 1);
        let q = ((sy * w + sx) * 4) as usize;
        s.extend_from_slice(&[px[q], px[q + 1], px[q + 2], 255]);
    } }
    Some(s)
}
unsafe fn pixels(w: &IWICImagingFactory, s: &IWICBitmapSource, max: u32) -> Result<(u32, u32, Vec<u8>)> {
    let (mut l, mut h) = (0, 0);
    s.GetSize(&mut l, &mut h)?;
    let mut src = s.clone();
    if l.max(h) > max { let k = max as f32 / l.max(h) as f32; (l, h) = (((l as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1)); let e = w.CreateBitmapScaler()?; e.Initialize(&src, l, h, WICBitmapInterpolationModeFant)?; src = e.cast()?; }
    let c = w.CreateFormatConverter()?;
    c.Initialize(&src, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
    let mut px = vec![0u8; (l * h * 4) as usize];
    c.CopyPixels(std::ptr::null(), l * 4, &mut px)?;
    Ok((l, h, px))
}
impl Gif {
    unsafe fn new(d: IWICBitmapDecoder, w: IWICImagingFactory, n: u32) -> Result<Gif> {
        let q = d.GetMetadataQueryReader();
        let v = |c: PCWSTR| q.as_ref().ok().and_then(|q| nombre(q, c));
        let (mut a, mut b) = (0, 0);
        d.GetFrame(0)?.GetSize(&mut a, &mut b)?;
        let (larg, haut) = (v(w!("/logscrdesc/Width")).unwrap_or(a).max(1), v(w!("/logscrdesc/Height")).unwrap_or(b).max(1));
        Ok(Gif { d, w, n, i: 0, toile: vec![0; (larg * haut * 4) as usize], sauve: vec![], larg, haut, reste: 0.0, jete: (0, [0; 4]) })
    }
    /// Pose l'image suivante sur la toile, comme le format le demande.
    unsafe fn avance(&mut self) -> Result<()> {
        if self.i == 0 { self.toile.fill(0); self.jete = (0, [0; 4]); }
        let (l, h) = (self.larg, self.haut);
        match self.jete { (2, [x, y, w, k]) => for j in y..(y + k).min(h) { let a = ((j * l + x.min(l)) * 4) as usize; let b = ((j * l + (x + w).min(l)) * 4) as usize; self.toile[a..b].fill(0); }, (3, _) if self.sauve.len() == self.toile.len() => self.toile.copy_from_slice(&self.sauve), _ => {} }
        let f = self.d.GetFrame(self.i)?;
        let q = f.GetMetadataQueryReader();
        let v = |c: PCWSTR| q.as_ref().ok().and_then(|q| nombre(q, c)).unwrap_or(0);
        let (x, y) = (v(w!("/imgdesc/Left")), v(w!("/imgdesc/Top")));
        let jete = v(w!("/grctlext/Disposal"));
        let d = v(w!("/grctlext/Delay"));
        let (w, k, px) = pixels(&self.w, &f.cast()?, u32::MAX)?;
        if jete == 3 { self.sauve = self.toile.clone(); }
        for j in 0..k { for i in 0..w { let (a, b) = (x + i, y + j); if a >= l || b >= h { continue; } let s = ((j * w + i) * 4) as usize; if px[s + 3] > 127 { let t = ((b * l + a) * 4) as usize; self.toile[t..t + 4].copy_from_slice(&px[s..s + 4]); } } }
        self.jete = (jete, [x, y, w, k]);
        // comme les navigateurs : les délais nuls valent un dixième de seconde
        self.reste = (self.reste + if d < 2 { 0.1 } else { d as f64 / 100.0 }).max(0.0);
        self.i = (self.i + 1) % self.n;
        Ok(())
    }
}
unsafe fn nombre(q: &IWICMetadataQueryReader, c: PCWSTR) -> Option<u32> {
    let mut v = windows::Win32::System::Com::StructuredStorage::PROPVARIANT::default();
    q.GetMetadataByName(c, &mut v).ok()?;
    windows::Win32::System::Com::StructuredStorage::PropVariantToUInt32(&v).ok()
}

/// Souris vue par un écran : tout est en hauteurs d'écran, sauf x et y (0 à 1).
#[derive(Clone, Default)]
pub struct Souris { pub x: f32, pub y: f32, pub la: f32, pub gouttes: [[f32; 4]; 16], pub queue: [[f32; 4]; 16] }
struct Toile { h: HWND, nom: String, ecran: isize, rc: RECT, sc: IDXGISwapChain1, rtv: Option<ID3D11RenderTargetView>, tampon: Tampon, chemin: String, couverte: bool, so: Souris, der: (f32, f32), cible: (f32, f32), distance: f32, i: usize, agite: Instant, bouton: bool, a_peindre: bool }

pub struct Atelier {
    pub b: Biblio, pub m: Moteur, sources: Vec<Rc<RefCell<Source>>>, toiles: Vec<Toile>, pub actif: bool, parent: HWND, hote: HWND, sureleve: bool,
    vu: Instant, der: Instant, pub pause: u8, images: u32, depuis: Instant, pub ips: u32, change: Instant, pub sale: bool, parent_proc: HANDLE,
    /// Écrans vus à la dernière installation, écran éteint, et date du dernier essai.
    vus: Vec<(isize, RECT)>, eteint: bool, essai: Instant, sur_pile: bool, dit: Instant, anime: Instant,
}
thread_local! { static AT: RefCell<Option<Atelier>> = const { RefCell::new(None) }; }
pub fn atelier<T>(f: impl FnOnce(&mut Atelier) -> T) -> Option<T> { AT.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f))) }

/// Où s'accrocher : (parent, icônes au-dessus de nous, bureau « surélevé » de Windows 11 24H2 et suivants).
unsafe fn bureau() -> Option<(HWND, HWND, bool)> {
    let p = FindWindowW(w!("Progman"), None).ok()?;
    let mut r = 0;
    // demande à l'Explorateur de séparer les icônes du fond ; sans effet s'il l'a déjà fait
    SendMessageTimeoutW(p, 0x052C, WPARAM(0xD), LPARAM(1), SMTO_NORMAL, 1000, Some(&mut r));
    if GetWindowLongPtrW(p, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP.0 != 0 { if let Ok(v) = FindWindowExW(Some(p), None, w!("SHELLDLL_DefView"), None) { return Some((p, v, true)); } }
    let mut h = None;
    while let Ok(x) = FindWindowExW(None, h, None, None) {
        if let Ok(v) = FindWindowExW(Some(x), None, w!("SHELLDLL_DefView"), None) {
            if let Ok(w) = FindWindowExW(None, Some(x), w!("WorkerW"), None) { return Some((w, v, false)); }
            return Some((p, v, x == p));
        }
        h = Some(x);
    }
    None
}
unsafe fn ecrans() -> Vec<(isize, RECT, String)> {
    unsafe extern "system" fn f(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
        let mut i = MONITORINFOEXW::default();
        i.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(m, &mut i as *mut _ as _).as_bool() { (*(l.0 as *mut Vec<(isize, RECT, String)>)).push((m.0 as isize, i.monitorInfo.rcMonitor, wz(&i.szDevice))); }
        true.into()
    }
    let mut v = vec![];
    let _ = EnumDisplayMonitors(None, None, Some(f), LPARAM(&mut v as *mut _ as isize));
    v.sort_by_key(|e: &(isize, RECT, String)| (e.1.left != 0 || e.1.top != 0, e.2.clone()));
    v
}
impl Atelier {
    pub unsafe fn noms_ecrans(&self) -> Vec<String> { ecrans().into_iter().map(|e| e.2).collect() }
    pub fn chemin_pour(&self, e: &str) -> String { self.b.par_ecran.get(e).cloned().filter(|c| self.b.fond(c).is_some()).unwrap_or_else(|| self.b.choix.clone()) }
    unsafe fn carte_perdue(&self) { if let Err(e) = self.m.d.GetDeviceRemovedReason() { journal(&format!("fonds animés : carte graphique réinitialisée ({e})")); std::process::exit(3); } }
    unsafe fn installe(&mut self) {
        self.toiles_otees();
        self.vus = ecrans().into_iter().map(|e| (e.0, e.1)).collect();
        self.essai = Instant::now();
        let g = self.vus.iter().fold((0, 0), |a, v| (a.0.max((v.1.right - v.1.left) as u32), a.1.max((v.1.bottom - v.1.top) as u32)));
        if g.0 > 0 { self.m.ecran = g; }
        let b = bureau();
        if b.is_none() { journal("fonds animés : bureau de Windows introuvable, fenêtre posée tout en bas"); }
        self.parent = b.map(|b| b.0).unwrap_or_default();
        self.hote = b.map(|b| b.1).unwrap_or_default();
        self.sureleve = matches!(b, Some((_, _, true)));
        let hi = GetModuleHandleW(None).unwrap();
        for (ecran, rc, nom) in ecrans() {
            let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
            let mut ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
            let sur = matches!(b, Some((_, _, true)));
            if sur { ex |= WS_EX_LAYERED; }
            let Ok(f) = CreateWindowExW(ex, w!("IlotsToile"), w!(""), WS_POPUP | WS_DISABLED, rc.left, rc.top, w, h, None, None, Some(hi.into()), None) else { continue };
            // la transparence se règle avant de changer de parent, sinon Windows 11 ne la compose pas
            if sur { let _ = SetLayeredWindowAttributes(f, COLORREF(0), 255, LWA_ALPHA); }
            if let Some((p, _, _)) = b {
                SetWindowLongPtrW(f, GWL_STYLE, (WS_CHILD | WS_DISABLED).0 as isize);
                if let Err(e) = SetParent(f, Some(p)) { journal(&format!("fonds animés : accrochage refusé : {e}")); }
                let mut o = [POINT { x: rc.left, y: rc.top }];
                MapWindowPoints(None, Some(p), &mut o);
                let _ = SetWindowPos(f, Some(if sur { self.hote } else { HWND_BOTTOM }), o[0].x, o[0].y, w, h, SWP_NOACTIVATE | SWP_FRAMECHANGED);
            } else { let _ = SetWindowPos(f, Some(HWND_BOTTOM), rc.left, rc.top, w, h, SWP_NOACTIVATE); }
            let sc = (|| -> Result<IDXGISwapChain1> {
                let fa: IDXGIFactory2 = self.m.d.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
                let mut d = DXGI_SWAP_CHAIN_DESC1 { Width: w as u32, Height: h as u32, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2, SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD, ..Default::default() };
                let s = fa.CreateSwapChainForHwnd(&self.m.d, f, &d, None, None).or_else(|_| { d.SwapEffect = DXGI_SWAP_EFFECT_DISCARD; d.BufferCount = 1; fa.CreateSwapChainForHwnd(&self.m.d, f, &d, None, None) })?;
                let _ = fa.MakeWindowAssociation(f, DXGI_MWA_NO_ALT_ENTER | DXGI_MWA_NO_WINDOW_CHANGES);
                Ok(s)
            })();
            match sc {
                Ok(sc) => self.toiles.push(Toile { h: f, nom, ecran, rc, sc, rtv: None, tampon: Tampon::default(), chemin: String::new(), couverte: false, so: Souris { x: 0.5, y: 0.5, ..Default::default() }, der: (-1.0, -1.0), cible: (0.5, 0.5), distance: 0.0, i: 0, agite: Instant::now(), bouton: false, a_peindre: true }),
                Err(e) => { journal(&format!("fonds animés : affichage impossible : {e}")); let _ = DestroyWindow(f); }
            }
        }
        journal(&format!("fonds animés : {} écran(s), bureau {}", self.toiles.len(), match b { Some((_, _, true)) => "surélevé", Some(_) => "classique", None => "absent" }));
        self.choisit();
    }
    /// Les fenêtres partent, les sources restent : une vidéo ne repart pas de zéro quand on ne fait que se raccrocher.
    unsafe fn toiles_otees(&mut self) {
        if self.toiles.is_empty() { return; }
        for t in self.toiles.drain(..) { let _ = DestroyWindow(t.h); }
        // sans cela, la carte graphique retient la dernière image
        self.m.c.ClearState(); self.m.c.Flush();
    }
    unsafe fn demonte(&mut self) { self.toiles_otees(); self.sources.clear(); }
    /// Accorde les sources ouvertes aux choix de la bibliothèque.
    pub unsafe fn choisit(&mut self) {
        self.m.muet = self.b.volume <= 0.0;
        let mut garde: Vec<Rc<RefCell<Source>>> = vec![];
        for i in 0..self.toiles.len() {
            let mut c = self.chemin_pour(&self.toiles[i].nom);
            for _ in 0..2 {
                if garde.iter().any(|s| s.borrow().chemin == c) { break; }
                if let Some(s) = self.sources.iter().find(|s| s.borrow().chemin == c) { garde.push(s.clone()); break; }
                let Some(f) = self.b.fond(&c).cloned() else { c = "scene:caracteres".into(); continue };
                match self.m.ouvre(&f) {
                    Ok(s) => { self.erreur(&c, ""); garde.push(Rc::new(RefCell::new(s))); break; }
                    Err(e) => { self.erreur(&c, &e); c = "scene:caracteres".into(); }
                }
            }
            if self.toiles[i].chemin != c { self.toiles[i].chemin = c; self.toiles[i].tampon = Tampon::default(); }
            self.toiles[i].a_peindre = true;
        }
        self.sources = garde;
        self.change = Instant::now();
    }
    fn erreur(&mut self, c: &str, e: &str) { if let Some(f) = self.b.liste.iter_mut().find(|f| f.chemin == c) { if f.erreur != e { f.erreur = e.into(); self.sale = true; self.b.ecrit(); } } }
    pub unsafe fn active(&mut self, on: bool) {
        if on == self.actif { return; }
        self.actif = on;
        if on { self.installe(); } else {
            self.demonte();
            // bureau classique : l'Explorateur doit repeindre ce que nous cachions
            if !self.parent.is_invalid() { let _ = RedrawWindow(Some(self.parent), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN); }
        }
    }
    pub fn repeint(&mut self) { for t in &mut self.toiles { t.a_peindre = true; } }
    /// Deux fois par seconde : ce qui doit s'arrêter, repartir ou se raccrocher.
    unsafe fn surveille(&mut self) {
        if !self.actif { self.pause = 0; return; }
        let e = ecrans();
        // carte graphique perdue (pilote mis à jour, réveil) : le processus repart à neuf
        self.carte_perdue();
        // écrans éteints : on ne démonte rien
        if e.is_empty() { self.pause = 3; for s in &self.sources { self.m.pause(&mut s.borrow_mut(), true); } return; }
        // comparé à ce qu'on a vu, pas à ce qui a réussi : un écran récalcitrant n'est retenté que toutes les 30 secondes
        let bouge = e.len() != self.vus.len() || e.iter().zip(&self.vus).any(|(e, t)| e.0 != t.0 || e.1 != t.1) || (self.toiles.len() < e.len() && self.essai.elapsed().as_secs() >= 30);
        let perdu = self.toiles.iter().any(|t| !IsWindow(Some(t.h)).as_bool()) || (!self.parent.is_invalid() && !IsWindow(Some(self.parent)).as_bool()) || (self.parent.is_invalid() && bureau().is_some());
        if bouge || perdu { self.installe(); }
        // l'Explorateur glisse parfois son propre fond par-dessus : on se remet juste sous les icônes
        else if self.sureleve && GetWindow(self.hote, GW_HWNDNEXT).map(|h| !self.toiles.iter().any(|t| t.h == h)).unwrap_or(true) { for t in &self.toiles { let _ = SetWindowPos(t.h, Some(self.hote), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); } }
        let mut s = windows::Win32::System::Power::SYSTEM_POWER_STATUS::default();
        let _ = windows::Win32::System::Power::GetSystemPowerStatus(&mut s);
        let sur_pile = s.ACLineStatus == 0;
        let verrou = { use windows::Win32::System::StationsAndDesktops::*; match OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_ACCESS_FLAGS(1)) { Ok(d) => { let _ = CloseDesktop(d); false } Err(_) => true } };
        self.sur_pile = sur_pile;
        let general = if verrou || self.eteint { 3 } else if sur_pile && (self.b.batterie == 2 || s.SystemStatusFlag == 1) { 2 } else { 0 };
        let l = applis::toutes();
        let mut couvertes = 0;
        for t in &mut self.toiles {
            let c = applis::plein_ecran(t.ecran, t.rc, &l) || (self.b.pause_agrandie && applis::agrandie(t.ecran, &l).is_some());
            if t.couverte && !c { t.a_peindre = true; }
            t.couverte = c;
            couvertes += c as usize;
        }
        self.pause = if general > 0 { general } else if couvertes == self.toiles.len() && couvertes > 0 { 1 } else { 0 };
        for s in &self.sources {
            let mut s = s.borrow_mut();
            let vue = general == 0 && self.toiles.iter().any(|t| t.chemin == s.chemin && !t.couverte);
            self.m.pause(&mut s, !vue);
        }
        if self.pause == 0 && self.b.rotation_min > 0 && self.change.elapsed().as_secs() >= self.b.rotation_min as u64 * 60 { self.b.avance(1); self.b.ecrit(); self.sale = true; self.choisit(); }
    }
    fn cadence(&self) -> f64 {
        // une image fixe qui ne réagit à rien n'a pas besoin qu'on la regarde soixante fois par seconde
        let vit = self.b.souris;
        let (mut mobile, mut reagit) = (false, false);
        for s in &self.sources {
            let s = s.borrow();
            if !matches!(s.g, Genre::Image) { mobile = true; }
            if let Some(f) = self.b.fond(&s.chemin) { reagit |= vit && (f.parallaxe || f.ondes || f.halo || f.trainee); }
        }
        let calme = self.toiles.iter().all(|t| !t.a_peindre && t.agite.elapsed().as_secs() >= 3);
        let n = self.b.images_s.clamp(10, 240);
        let n = if mobile { n } else if !reagit && calme { 4 } else if calme { 30 } else { n };
        1.0 / if self.sur_pile && self.b.batterie == 1 { n.min(30) } else { n } as f64
    }
    /// Une image. Rend false si rien n'a bougé.
    unsafe fn image(&mut self, dt: f64) -> bool {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        // la souris ne fait des vagues que sur le bureau, pas quand elle travaille dans une fenêtre
        let sous = GetAncestor(WindowFromPoint(p), GA_ROOT);
        let bureau = matches!(classe(sous).as_str(), "Progman" | "WorkerW" | "IlotsToile" | "#32769") || sous.is_invalid();
        let clic = bureau && GetAsyncKeyState(clic_gauche()) < 0;
        let d = dt as f32;
        let vit = self.b.souris;
        self.m.ascii_s = self.b.ascii_s.clamp(5, 240);
        let mut nouvelles: Vec<String> = vec![];
        let mut echecs = vec![];
        for s in &self.sources {
            let mut s = s.borrow_mut();
            if s.arretee { continue; }
            let Some(f) = self.b.fond(&s.chemin).cloned() else { continue };
            match self.m.anime(&mut s, &f, dt, self.b.volume) {
                Ok(true) => {
                    nouvelles.push(s.chemin.clone());
                    // première image d'une vidéo : elle donne la vignette si l'Explorateur n'en avait pas
                    if !s.vue { s.vue = true; if !fichier_vignette(&s.chemin).exists() { if let Ok(px) = self.m.cliche(&s, &Fond { parallaxe: false, ondes: false, ..f }, VIG.0, VIG.1, &Souris::default()) { let _ = std::fs::write(fichier_vignette(&s.chemin), px); self.sale = true; } } }
                }
                Ok(false) => {}
                Err(e) => echecs.push((s.chemin.clone(), e)),
            }
        }
        echecs.retain_mut(|(c, e)| {
            if e != RELANCE { return true; }
            let Some(f) = self.b.fond(c).cloned() else { return false };
            self.m.muet = self.b.volume <= 0.0;
            let n = match self.m.ouvre(&f) { Ok(n) => n, Err(x) => { *e = x; return true; } };
            if let (mut n, Some(s)) = (n, self.sources.iter().find(|s| &s.borrow().chemin == c)) { n.vue = true; let mut s = s.borrow_mut(); let sans = |s: &Source| matches!(&s.g, Genre::Video { evt, .. } if evt.bmp.is_some()); if sans(&n) == sans(&s) { n.tex = s.tex.take(); } *s = n; }
            false
        });
        if !echecs.is_empty() { self.carte_perdue(); for (c, e) in &echecs { journal(&format!("fond {c} : {e}")); self.erreur(c, e); } self.sources.retain(|s| !echecs.iter().any(|e| e.0 == s.borrow().chemin)); for t in &mut self.toiles { if echecs.iter().any(|e| e.0 == t.chemin) { t.chemin.clear(); } } self.repli(); return false; }
        let mut fait = false;
        let loin = Souris { x: -9.0, y: -9.0, ..Default::default() };
        for t in &mut self.toiles {
            if t.couverte { continue; }
            let Some(f) = self.b.fond(&t.chemin) else { continue };
            // effets coupés : le fond se dessine comme si la souris n'existait pas
            let coupe;
            let f = if vit { f } else { coupe = Fond { parallaxe: false, ondes: false, halo: false, trainee: false, ..f.clone() }; &coupe };
            let Some(s) = self.sources.iter().find(|s| s.borrow().chemin == t.chemin) else { continue };
            let h = (t.rc.bottom - t.rc.top) as f32;
            let w = (t.rc.right - t.rc.left) as f32;
            let ici = p.x >= t.rc.left && p.x < t.rc.right && p.y >= t.rc.top && p.y < t.rc.bottom;
            let (x, y) = ((p.x - t.rc.left) as f32 / h, (p.y - t.rc.top) as f32 / h);
            for g in &mut t.so.gouttes { if g[3] > 0.0 { g[2] += d; if g[2] > 2.2 { g[3] = 0.0; } } }
            for q in &mut t.so.queue { if q[2] > 0.0 { q[2] += d; } }
            if ici {
                let saut = if t.der.0 < 0.0 { 0.0 } else { (x - t.der.0).hypot(y - t.der.1) };
                if saut > 0.0005 { t.agite = Instant::now(); }
                t.cible = (x * h / w, y);
                if bureau {
                    t.distance += saut;
                    if t.distance > 0.05 { let v = (saut / d.max(0.004) * 0.35).clamp(0.12, 0.7); t.so.gouttes[t.i] = [x, y, 0.0, v]; t.i = (t.i + 1) % 16; t.distance = 0.0; }
                    if clic && !t.bouton { t.so.gouttes[t.i] = [x, y, 0.0, 1.9]; t.i = (t.i + 1) % 16; t.agite = Instant::now(); }
                    if saut > 0.004 || t.so.queue[0][2] <= 0.0 { t.so.queue.rotate_right(1); t.so.queue[0] = [x, y, 0.001, 0.0]; }
                }
                t.der = (x, y);
            } else { t.der.0 = -1.0; }
            t.bouton = clic;
            let k = 1.0 - (-d * 9.0).exp();
            let (dx, dy) = (t.cible.0 - t.so.x, t.cible.1 - t.so.y);
            t.so.x += dx * k; t.so.y += dy * k;
            let la = if ici && bureau { 1.0 } else { 0.0 };
            let dl = la - t.so.la;
            t.so.la += dl * (1.0 - (-d * 5.0).exp());
            // une image ou une vidéo ne se redessine que si elle change ou si un effet bouge encore
            let effet = ((f.parallaxe || f.halo) && (dx.abs() + dy.abs() > 0.0006)) || (f.halo && dl.abs() > 0.01) || (f.ondes && t.so.gouttes.iter().any(|g| g[3] > 0.0)) || (f.trainee && t.so.queue.iter().any(|q| q[2] > 0.0 && q[2] < 1.0));
            if !(nouvelles.contains(&t.chemin) || effet || t.a_peindre) { continue; }
            if t.rtv.is_none() { t.rtv = t.sc.GetBuffer::<ID3D11Texture2D>(0).and_then(|b| self.m.rtv(&b)).ok(); }
            let Some(r) = &t.rtv else { continue };
            match self.m.dessine(&s.borrow(), f, r, &mut t.tampon, w as u32, h as u32, if vit { &t.so } else { &loin }, (0.0, 0.0)) {
                Ok(true) => {
                    let p = t.sc.Present(0, DXGI_PRESENT(0));
                    if p == DXGI_ERROR_DEVICE_REMOVED || p == DXGI_ERROR_DEVICE_RESET { journal("fonds animés : carte graphique réinitialisée"); std::process::exit(3); }
                    // visible seulement une fois la première image prête : pas d'éclair noir
                    if t.a_peindre { let _ = ShowWindow(t.h, SW_SHOWNOACTIVATE); t.a_peindre = false; }
                    fait = true;
                }
                Ok(false) => {}
                Err(e) => {
                    if let Err(e) = self.m.d.GetDeviceRemovedReason() { journal(&format!("fonds animés : carte graphique réinitialisée ({e})")); std::process::exit(3); }
                    if self.dit.elapsed().as_secs() >= 1 { self.dit = Instant::now(); journal(&format!("fonds animés : dessin impossible : {e}")); }
                }
            }
        }
        if fait { self.images += 1; }
        fait
    }
    /// Un fond vient de lâcher : on montre une scène fournie à la place.
    unsafe fn repli(&mut self) {
        let c = "scene:caracteres".to_string();
        if !self.sources.iter().any(|s| s.borrow().chemin == c) { if let Some(f) = self.b.fond(&c).cloned() { if let Ok(s) = self.m.ouvre(&f) { self.sources.push(Rc::new(RefCell::new(s))); } } }
        for t in &mut self.toiles { if t.chemin.is_empty() { t.chemin = c.clone(); t.a_peindre = true; } }
        self.sale = true;
    }
}
unsafe extern "system" fn p_toile(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m { WM_ERASEBKGND => LRESULT(1), WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize), _ => DefWindowProcW(h, m, w, l) }
}
unsafe extern "system" fn p_lien(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_FOND if w.0 == ETAT => return LRESULT(atelier(|a| if a.actif { a.pause as isize | (a.ips as isize) << 8 } else { 4 }).unwrap_or(0)),
        WM_FOND => ordre(w.0),
        WM_COPYDATA => {
            let d = &*(l.0 as *const windows::Win32::System::DataExchange::COPYDATASTRUCT);
            if d.cbData < 2 || d.cbData > 1 << 16 || d.lpData.is_null() { return LRESULT(0); }
            RECUS.lock().unwrap().push(String::from_utf16_lossy(std::slice::from_raw_parts(d.lpData as *const u16, d.cbData as usize / 2)));
            // on répond d'abord : ouvrir une vidéo prend du temps, et la barre attend
            let _ = PostMessageW(Some(h), WM_FOND, WPARAM(DEPOSE), LPARAM(0));
            return LRESULT(1);
        }
        WM_TIMER => {
            let (p, i) = atelier(|a| if a.actif { (a.pause, a.ips) } else { (4, 0) }).unwrap_or((0, 0));
            if let Ok(c) = FindWindowW(w!("IlotsCentre"), None) { let _ = PostMessageW(Some(c), WM_FOND_ETAT, WPARAM(p as usize), LPARAM(i as isize)); }
        }
        WM_POWERBROADCAST => {
            if w.0 as u32 == PBT_POWERSETTINGCHANGE && l.0 != 0 {
                let s = &*(l.0 as *const windows::Win32::System::Power::POWERBROADCAST_SETTING);
                if s.PowerSetting == windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE { let e = s.Data[0] == 0; atelier(|a| { a.eteint = e; a.vu = Instant::now() - Duration::from_secs(5); }); }
            }
            return LRESULT(1);
        }
        WM_CLOSE | WM_ENDSESSION => { atelier(|a| a.active(false)); PostQuitMessage(0); }
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
/// Prévient Îlots que le fond a été allumé ou éteint depuis la galerie.
pub unsafe fn previent(on: bool) { if let Ok(h) = FindWindowW(w!("IlotsCentre"), None) { let _ = PostMessageW(Some(h), WM_FOND, WPARAM(on as usize), LPARAM(0)); } }
unsafe fn ordre(o: usize) {
    match o {
        ACTIVE => { atelier(|a| a.active(true)); }
        ARRETE => { atelier(|a| a.active(false)); if !galerie::ouverte() { PostQuitMessage(0); } }
        SUIVANT | PRECEDENT => { atelier(|a| { a.b.avance(if o == SUIVANT { 1 } else { -1 }); a.b.ecrit(); a.choisit(); a.sale = true; }); }
        GALERIE => galerie::ouvre(),
        REPEINT => { recolte(); galerie::rafraichit(); return; }
        DEPOSE => { let l = std::mem::take(&mut *RECUS.lock().unwrap()); if !l.is_empty() { depose(&l); } return; }
        // une fenêtre a changé de forme : on regarde tout de suite s'il faut s'arrêter ou repartir
        REGARDE => { atelier(|a| a.vu = Instant::now() - Duration::from_secs(5)); return; }
        SOURIS => { atelier(|a| { a.b.souris = !a.b.souris; a.b.ecrit(); a.repeint(); }); }
        _ => {}
    }
    galerie::rafraichit();
}
/// Téléchargements terminés : ils entrent dans la bibliothèque, et le dernier devient le fond.
unsafe fn recolte() {
    for (f, nom, credit, v) in galerie::finis() { adopte(&f, &nom, &credit, v.as_ref()); }
}
/// Ajoute un fichier connu par son titre, et l'affiche.
pub unsafe fn adopte(f: &str, nom: &str, credit: &str, v: Option<&Img>) {
    if let Some(v) = v { pose_vignette(f, v); }
    atelier(|a| { if let Some(c) = a.b.ajoute(f) { if let Some(x) = a.b.liste.iter_mut().find(|x| x.chemin == c) { x.nom = nom.into(); x.credit = credit.into(); x.erreur.clear(); } } });
    depose(&[f.to_string()]);
}
/// Fichiers déposés : ajoutés, et le premier devient le fond.
pub unsafe fn depose(l: &[String]) {
    let allume = atelier(|a| {
        let mut un = None;
        for f in l { let c = a.b.ajoute(f); un = un.or(c); }
        let c = un?;
        a.b.choix = c; a.b.par_ecran.clear(); a.b.ecrit(); a.sale = true;
        if a.actif { a.choisit(); Some(false) } else { a.active(true); Some(true) }
    }).flatten();
    if allume == Some(true) { previent(true); }
    galerie::rafraichit();
}

/// Le processus enfant : `--fond <pid du parent> <ordre> [fichiers]`.
pub unsafe fn processus(args: &[String]) {
    let _v = CreateMutexW(None, true, w!("Local\\IlotsFondUnique"));
    if GetLastError() == ERROR_ALREADY_EXISTS { return; }
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    // le fond passe après tout le reste
    let _ = SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
    let hi: HINSTANCE = GetModuleHandleW(None).unwrap().into();
    for (n, p) in [(w!("IlotsToile"), p_toile as unsafe extern "system" fn(_, _, _, _) -> _), (CLASSE, p_lien), (w!("IlotsGalerie"), galerie::p_galerie)] { RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(p), hInstance: hi, lpszClassName: n, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), style: CS_DBLCLKS, ..Default::default() }); }
    let m = match Moteur::new() { Ok(m) => m, Err(e) => { journal(&format!("fonds animés : Direct3D indisponible : {e}")); return; } };
    let parent = args.first().and_then(|p| p.parse().ok()).and_then(|p| OpenProcess(PROCESS_SYNCHRONIZE, false, p).ok()).unwrap_or_default();
    let n = Instant::now();
    AT.with(|a| *a.borrow_mut() = Some(Atelier { b: Biblio::lit(), m, sources: vec![], toiles: vec![], actif: false, parent: HWND::default(), hote: HWND::default(), sureleve: false, vu: n - Duration::from_secs(9), der: n, pause: 0, images: 0, depuis: n, ips: 0, change: n, sale: false, parent_proc: parent, vus: vec![], eteint: false, essai: n, sur_pile: false, dit: n - Duration::from_secs(9), anime: n }));
    if let Ok(h) = CreateWindowExW(WS_EX_TOOLWINDOW, CLASSE, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(hi), None) {
        SetTimer(Some(h), 1, 1000, None);
        let _ = windows::Win32::System::Power::RegisterPowerSettingNotification(HANDLE(h.0), &windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_WINDOW_HANDLE);
    }
    if args.len() > 2 { depose(&args[2..]); } else { ordre(args.get(1).and_then(|o| o.parse().ok()).unwrap_or(ACTIVE)); }
    let reveil = CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0).or_else(|_| CreateWaitableTimerExW(None, None, 0, TIMER_ALL_ACCESS.0)).unwrap_or_default();
    let mut msg = MSG::default();
    loop {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            if msg.message == WM_QUIT { atelier(|a| a.active(false)); let _ = MFShutdown(); return; }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let attente = atelier(|a| {
            if !a.parent_proc.is_invalid() && WaitForSingleObject(a.parent_proc, 0) == WAIT_OBJECT_0 { a.active(false); PostQuitMessage(0); return 0.0; }
            if a.vu.elapsed().as_millis() > if a.pause > 0 { 950 } else { 450 } { a.vu = Instant::now(); a.surveille(); }
            if a.depuis.elapsed().as_millis() >= 1000 { a.ips = (a.images as f32 / a.depuis.elapsed().as_secs_f32()).round() as u32; a.images = 0; a.depuis = Instant::now(); }
            // en pause : on ne se réveille que pour regarder si la voie est libre
            if !a.actif || a.pause > 0 { a.der = Instant::now(); a.anime = a.der; return if a.vu.elapsed().as_secs() >= 4 { 0.001 } else { 0.5 }; }
            let pas = a.cadence();
            let e = a.der.elapsed().as_secs_f64();
            if e + 0.0008 >= pas {
                // l'échéance avance d'un pas exact : les petits retards de réveil ne s'additionnent plus
                let prevue = a.der + Duration::from_secs_f64(pas);
                a.der = if e < 2.0 * pas { prevue } else { Instant::now() };
                let dt = a.anime.elapsed().as_secs_f64().min(0.25);
                a.anime = Instant::now();
                a.image(dt);
            }
            (pas - a.der.elapsed().as_secs_f64()).max(0.0005)
        }).unwrap_or(0.01);
        if atelier(|a| std::mem::take(&mut a.sale)).unwrap_or(false) { galerie::rafraichit(); }
        galerie::travaille();
        let q = -((attente * 1e7) as i64).max(1);
        let _ = SetWaitableTimer(reveil, &q, 0, None, None, false);
        MsgWaitForMultipleObjects(Some(&[reveil]), false, 600, QS_ALLINPUT);
    }
}
/// Essais : chaque fond rendu dans un fichier.
pub unsafe fn essai(dossier: &str, fichiers: &[String]) {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let mut m = match Moteur::new() { Ok(m) => m, Err(e) => { println!("moteur : {e}"); return; } };
    let mut b = Biblio { liste: vec![], ..Default::default() };
    for (c, n) in ASCII.iter().map(|a| (a.cle, a.nom)).chain(SCENES) { b.liste.push(Fond { chemin: format!("scene:{c}"), nom: n.into(), ondes: false, parallaxe: false, ..Default::default() }); }
    for f in fichiers { println!("ajout {f} : {:?}", b.ajoute(f)); }
    let mut so = Souris { x: 0.62, y: 0.45, la: 1.0, ..Default::default() };
    so.gouttes[0] = [0.8, 0.5, 0.45, 1.9]; so.gouttes[1] = [1.3, 0.35, 0.25, 0.7];
    for i in 0..16 { let a = i as f32 * 0.12; so.queue[i] = [1.1 + a.cos() * 0.3, 0.45 + a.sin() * 0.3, 0.01 + i as f32 * 0.05, 0.0]; }
    for (i, f) in b.liste.iter().enumerate() {
        let mut s = match m.ouvre(f) { Ok(s) => s, Err(e) => { println!("{i} {} : {e}", f.nom); continue; } };
        let t0 = Instant::now();
        let mut n = 0;
        while t0.elapsed().as_secs_f32() < 1.2 { match m.anime(&mut s, f, 0.033, 0.0) { Ok(true) => n += 1, Ok(false) => {} Err(e) => { println!("{i} {} : {e}", f.nom); break; } } std::thread::sleep(Duration::from_millis(33)); }
        s.t = 21.0;
        let f = Fond { trainee: i > 11, ..f.clone() };
        match m.cliche(&s, &f, 960, 540, &so) { Ok(px) => { let mut o = 960u32.to_le_bytes().to_vec(); o.extend(540u32.to_le_bytes()); o.extend(px); let _ = std::fs::write(format!("{dossier}/fond{i}.bgra"), o); println!("{i} {} : ok, {n} images", f.nom); } Err(e) => println!("{i} {} : {e}", f.nom) }
    }
}

/// Essais d'un fond ASCII en cours d'écriture. Le fichier commence par `//@palette r g b r g b r g b halo`.
pub unsafe fn essai_ascii(fichier: &str, dossier: &str, l: u32, h: u32, instants: &[f64]) {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let Ok(corps) = std::fs::read_to_string(fichier) else { println!("fichier introuvable"); return };
    let p: Vec<f32> = corps.lines().find_map(|l| l.strip_prefix("//@palette")).unwrap_or("").split_whitespace().filter_map(|x| x.parse().ok()).collect();
    if p.len() != 10 { println!("palette : 10 nombres attendus, {} lus", p.len()); return; }
    let m = match Moteur::new() { Ok(m) => m, Err(e) => { println!("moteur : {e}"); return; } };
    let code = format!("{ASCII_BASE}\n{}\n#line 1\n{corps}\nfloat4 ps(E e) : SV_Target {{ ici = e.pos.xy; o = 0; dessin(); return o; }}", morceau(include_str!("ascii.hlsl"), "commun").unwrap());
    let b = match compile(&code, s!("ps"), s!("ps_4_0"), D3DCOMPILE_OPTIMIZATION_LEVEL1 | D3DCOMPILE_IEEE_STRICTNESS) { Ok(b) => b, Err(e) => { println!("ERREUR HLSL : {e}"); return; } };
    let n = std::path::Path::new(fichier).file_stem().unwrap().to_string_lossy().to_string();
    let _ = std::fs::write(format!("{dossier}/{n}.cso"), &b);
    let mut ps = None;
    if let Err(e) = m.d.CreatePixelShader(&b, None, Some(&mut ps)) { println!("refusé : {e}"); return; }
    let a: &'static Ascii = Box::leak(Box::new(Ascii { cle: "", nom: "", c: [[p[0], p[1], p[2]], [p[3], p[4], p[5]], [p[6], p[7], p[8]]], halo: p[9], vignette: &[], pret: &[] }));
    let f = Fond { parallaxe: false, ondes: false, ..Default::default() };
    let mut s = Source { chemin: String::new(), g: Genre::Ascii(ps.unwrap(), a), tex: None, arretee: false, t: 0.0, mur: 0.0, pas: -1.0, fige: 0.0, neuve: true, vit: -1.0, vol: -1.0, vue: true };
    for t in instants {
        s.t = t - 20.0;
        let d = Instant::now();
        match m.cliche(&s, &f, l, h, &Souris::default()) { Ok(px) => { let mut o = l.to_le_bytes().to_vec(); o.extend(h.to_le_bytes()); o.extend(px); let _ = std::fs::write(format!("{dossier}/{n}_{t}.bgra"), o); println!("{n} à {t} s : ok ({} ms, processeur seul)", d.elapsed().as_millis()); } Err(e) => println!("{t} : {e}") }
    }
}
