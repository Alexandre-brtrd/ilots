//! D'où viennent les fonds : Workshop de Wallpaper Engine déjà téléchargé, banques libres en ligne, dossier Téléchargements.
//! Les idées de source (Steam par le registre, NASA, Wikimedia, Wallhaven sans clé) viennent de frame-rust (MIT / Apache-2.0).
use crate::config::{dossier, journal};
use crate::fond::{self, reconnu, IMAGES, VIDEOS, VIG};
use crate::gfx::Img;
use crate::util::*;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Source { Nasa, Wikimedia, Wallhaven }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item { pub id: String, pub titre: String, pub credit: String, apercu: String, pub fichier: String, pub detail: String }
pub struct Etat {
    pub workshop: Vec<Item>, /// Fonds du Workshop d'un type que nous ne lisons pas.
    pub autres: usize, pub steam: bool, pub lu: bool,
    pub source: Source, pub texte: String, pub res: Vec<Item>, page: u32, pub suite: bool, pub occupe: bool, pub erreur: Option<String>, demande: u64,
    /// Téléchargements en cours (0 à 1), et ceux qui viennent d'aboutir : (fichier, nom, crédit).
    pub cours: HashMap<String, f32>, pub finis: Vec<(String, String, String, Option<Img>)>,
    /// Vidéos apparues dans le dossier Téléchargements.
    pub recus: Vec<String>,
    pub vig: HashMap<String, Img>,
}
pub type Partage = Arc<Mutex<Etat>>;
pub enum Ordre { Workshop, Cherche(bool), Prend(Item) }
/// La galerie est ouverte : c'est le seul moment où l'on regarde le dossier Téléchargements.
pub static VEILLE: AtomicBool = AtomicBool::new(false);

fn reveille() { unsafe { fond::envoie(fond::REPEINT); } }
pub fn demarre() -> (Partage, Sender<Ordre>) {
    let p: Partage = Arc::new(Mutex::new(Etat { workshop: vec![], autres: 0, steam: false, lu: false, source: Source::Nasa, texte: String::new(), res: vec![], page: 0, suite: false, occupe: false, erreur: None, demande: 0, cours: HashMap::new(), finis: vec![], recus: vec![], vig: HashMap::new() }));
    let (tx, rx) = channel();
    let q = p.clone();
    std::thread::spawn(move || {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        while let Ok(o) = rx.recv() { match o {
            Ordre::Workshop => { workshop(&q); reveille(); }
            Ordre::Cherche(suite) => { cherche(&q, suite); }
            Ordre::Prend(i) => {
                // un fil par fichier : la recherche reste disponible pendant ce temps
                if q.lock().unwrap().cours.insert(i.id.clone(), 0.0).is_some() { continue; }
                reveille();
                let q = q.clone();
                std::thread::spawn(move || {
                    let r = telecharge(&q, &i);
                    let mut e = q.lock().unwrap();
                    e.cours.remove(&i.id);
                    match r { Ok(f) => { let v = e.vig.get(&i.id).cloned(); e.finis.push((f, i.titre.clone(), i.credit.clone(), v)); e.erreur = None; } Err(m) => { journal(&format!("téléchargement de {} : {m}", i.fichier)); e.erreur = Some(m); } }
                    drop(e); reveille();
                });
            }
        } }
    });
    let q = p.clone();
    std::thread::spawn(move || {
        let Some(d) = telechargements() else { return };
        let mut vus: Option<HashSet<PathBuf>> = None;
        let mut tailles: HashMap<PathBuf, u64> = HashMap::new();
        loop {
            std::thread::sleep(Duration::from_millis(1800));
            if !VEILLE.load(Relaxed) { continue; }
            let l: Vec<PathBuf> = std::fs::read_dir(&d).map(|r| r.flatten().map(|e| e.path()).filter(|p| VIDEOS.contains(&ext(p).as_str())).collect()).unwrap_or_default();
            let Some(v) = &mut vus else { vus = Some(l.into_iter().collect()); continue };
            for f in l {
                if v.contains(&f) { continue; }
                let t = std::fs::metadata(&f).map(|m| m.len()).unwrap_or(0);
                // la taille ne bouge plus : le navigateur a fini d'écrire
                if t > 0 && tailles.insert(f.clone(), t) == Some(t) { v.insert(f.clone()); q.lock().unwrap().recus.push(f.display().to_string()); reveille(); }
            }
        }
    });
    (p, tx)
}
fn ext(p: &Path) -> String { p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default() }
pub fn telechargements() -> Option<PathBuf> {
    use windows::Win32::UI::Shell::*;
    if let Some(d) = std::env::var_os("ILOTS_TELECHARGEMENTS") { return Some(d.into()); }
    unsafe { let b = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?; let s = b.to_string().ok(); CoTaskMemFree(Some(b.0 as _)); s.map(PathBuf::from) }
}

// ---- Steam ----
fn registre(r: HKEY, k: PCWSTR, v: PCWSTR) -> Option<String> {
    let mut b = [0u16; 1024];
    let mut n = 2048u32;
    unsafe { RegGetValueW(r, k, v, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)).is_ok().then(|| wz(&b)).filter(|s| !s.is_empty()) }
}
/// Toutes les bibliothèques Steam : le jeu peut être sur un autre disque que Steam.
fn bibliotheques() -> Vec<PathBuf> {
    let mut l: Vec<PathBuf> = vec![];
    if let Some(d) = std::env::var_os("ILOTS_STEAM") { l.push(d.into()); }
    for (r, k, v) in [(HKEY_CURRENT_USER, w!("Software\\Valve\\Steam"), w!("SteamPath")), (HKEY_LOCAL_MACHINE, w!("SOFTWARE\\WOW6432Node\\Valve\\Steam"), w!("InstallPath"))] { if let Some(s) = registre(r, k, v) { l.push(s.replace('/', "\\").into()); } }
    l.push("C:\\Program Files (x86)\\Steam".into());
    for s in l.clone() {
        let Ok(t) = std::fs::read_to_string(s.join("steamapps").join("libraryfolders.vdf")) else { continue };
        for li in t.lines() { let m: Vec<&str> = li.split('"').collect(); if m.len() >= 4 && m[1].eq_ignore_ascii_case("path") { l.push(m[3].replace("\\\\", "\\").into()); } }
    }
    let mut vus = HashSet::new();
    l.retain(|p| p.is_dir() && vus.insert(p.display().to_string().to_lowercase().trim_end_matches('\\').to_string()));
    l
}
fn workshop(p: &Partage) {
    let (mut l, mut autres, mut steam) = (vec![], 0, false);
    for b in bibliotheques() {
        for (d, atelier) in [(b.join("steamapps\\workshop\\content\\431960"), true), (b.join("steamapps\\common\\wallpaper_engine\\projects\\myprojects"), false)] {
            let Ok(r) = std::fs::read_dir(&d) else { continue };
            steam = true;
            for d in r.flatten().map(|e| e.path()).filter(|d| d.is_dir()) {
                let Some(v) = std::fs::read(d.join("project.json")).ok().and_then(|s| serde_json::from_slice::<Value>(s.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&s)).ok()) else { continue };
                let f = v["file"].as_str().unwrap_or("");
                // le fichier doit rester dans le dossier du fond
                let c = Path::new(f);
                let sur = !f.is_empty() && !c.is_absolute() && !c.components().any(|c| matches!(c, std::path::Component::ParentDir | std::path::Component::Prefix(_)));
                let e = ext(c);
                if !sur || !(VIDEOS.contains(&e.as_str()) || IMAGES.contains(&e.as_str())) || !d.join(f).is_file() { autres += 1; continue; }
                let id = d.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let ap = v["preview"].as_str().filter(|a| !a.contains("..") && !a.contains(':')).map(|a| d.join(a)).filter(|a| a.is_file()).or_else(|| ["preview.jpg", "preview.gif", "preview.png"].iter().map(|n| d.join(n)).find(|a| a.is_file()));
                l.push(Item { titre: v["title"].as_str().unwrap_or(&id).trim().to_string(), credit: if atelier { format!("Steam Workshop · {id}") } else { String::new() }, apercu: ap.map(|a| a.display().to_string()).unwrap_or_default(), fichier: d.join(f).display().to_string(), detail: e, id: format!("ws-{id}") });
            }
        }
    }
    l.sort_by_key(|i| i.titre.to_lowercase());
    let manque: Vec<Item> = { let mut e = p.lock().unwrap(); e.workshop = l.clone(); e.autres = autres; e.steam = steam; e.lu = true; l.into_iter().filter(|i| !e.vig.contains_key(&i.id)).collect() };
    reveille();
    apercus(p, manque);
}

// ---- en ligne ----
fn code(t: &str) -> String { t.trim().bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }
fn propre(t: &str) -> String {
    let (mut s, mut dans) = (String::new(), false);
    for c in t.chars() { match c { '<' => dans = true, '>' => dans = false, c if !dans => s.push(c), _ => {} } }
    s.replace("&amp;", "&").replace("&quot;", "\"").replace("&#39;", "'").replace("&nbsp;", " ").split_whitespace().collect::<Vec<_>>().join(" ")
}
fn cherche(p: &Partage, suite: bool) {
    let (src, t, page, n) = { let mut e = p.lock().unwrap(); if !suite { e.res.clear(); e.page = 0; } e.page += 1; e.demande += 1; e.occupe = true; e.erreur = None; e.suite = false; (e.source, e.texte.clone(), e.page, e.demande) };
    reveille();
    let vide = t.trim().is_empty();
    let u = match src {
        Source::Nasa => format!("https://images-api.nasa.gov/search?q={}&media_type=video&page={page}&page_size=18", if vide { "timelapse".into() } else { code(&t) }),
        Source::Wikimedia => format!("https://commons.wikimedia.org/w/api.php?action=query&generator=search&gsrnamespace=6&gsrsearch={}&gsrlimit=18&gsroffset={}&prop=imageinfo&iiprop=url|size|mime|extmetadata&iiextmetadatafilter=LicenseShortName|Artist&iiurlwidth=360&format=json", code(&format!("filetype:video {}", if vide { "time-lapse" } else { &t })), (page - 1) * 18).replace('|', "%7C"),
        Source::Wallhaven => format!("https://wallhaven.cc/api/v1/search?categories=111&purity=100&atleast=1920x1080&page={page}{}", if vide { "&sorting=toplist&topRange=1M".into() } else { format!("&sorting=relevance&q={}", code(&t)) }),
    };
    let r = octets(&u, 8 << 20).and_then(|b| serde_json::from_slice::<Value>(&b).map_err(|_| "Réponse illisible".to_string()));
    let l = r.as_ref().map(|v| match src { Source::Nasa => nasa(v), Source::Wikimedia => wikimedia(v), Source::Wallhaven => wallhaven(v) });
    let mut e = p.lock().unwrap();
    e.occupe = false;
    if e.demande != n { return; }
    let manque = match l {
        Ok((l, suite)) => { e.suite = suite; if l.is_empty() && e.res.is_empty() { e.erreur = Some("Rien trouvé. Les recherches en anglais donnent plus de résultats.".into()); } let l: Vec<Item> = l.into_iter().filter(|i| !e.res.iter().any(|r| r.id == i.id)).collect(); e.res.extend(l.clone()); l.into_iter().filter(|i| !e.vig.contains_key(&i.id)).collect() }
        Err(m) => { journal(&format!("recherche en ligne : {m}")); e.erreur = Some("Pas de réponse du site pour le moment".into()); vec![] }
    };
    drop(e); reveille();
    apercus(p, manque);
}
pub fn nasa(v: &Value) -> (Vec<Item>, bool) {
    let c = &v["collection"];
    let l = c["items"].as_array().map(|l| l.iter().filter_map(|i| {
        let d = &i["data"][0];
        let id = d["nasa_id"].as_str()?;
        let li = i["links"].as_array();
        let ap = li.and_then(|l| l.iter().find(|x| x["rel"] == "preview").or(l.first())).and_then(|x| x["href"].as_str()).unwrap_or("").replace("http://", "https://").replace(' ', "%20");
        Some(Item { id: format!("nasa-{id}"), titre: d["title"].as_str().unwrap_or(id).trim().into(), credit: format!("NASA{} · domaine public", d["center"].as_str().map(|c| format!("/{c}")).unwrap_or_default()), apercu: ap, fichier: format!("https://images-api.nasa.gov/asset/{}", code(id)), detail: "vidéo".into() })
    }).collect()).unwrap_or_default();
    (l, c["links"].as_array().map(|l| l.iter().any(|x| x["rel"] == "next")).unwrap_or(false))
}
pub fn wikimedia(v: &Value) -> (Vec<Item>, bool) {
    let mut l: Vec<(i64, Item)> = v["query"]["pages"].as_object().map(|m| m.values().filter_map(|e| {
        let i = &e["imageinfo"][0];
        // l'Ogg de Wikimedia n'est pas lu par Windows
        if !matches!(i["mime"].as_str()?, "video/webm" | "video/mp4") || i["size"].as_u64()? > MAX as u64 || i["width"].as_u64()? < 960 { return None; }
        let x = |k: &str| i["extmetadata"][k]["value"].as_str().map(propre).unwrap_or_default();
        let lic = x("LicenseShortName");
        let bas = lic.to_lowercase();
        if !(bas.contains("cc0") || bas.contains("public domain") || bas.starts_with("pd") || bas.contains("cc by") || bas.contains("cc-by")) { return None; }
        let t = e["title"].as_str()?;
        let a: String = x("Artist").chars().take(60).collect();
        Some((e["index"].as_i64().unwrap_or(0), Item { id: format!("wm-{}", e["pageid"].as_i64().unwrap_or(0)), titre: t.trim_start_matches("File:").rsplit_once('.').map(|s| s.0).unwrap_or(t).replace('_', " "), credit: format!("{} · {lic} · Wikimedia Commons", if a.is_empty() { "Auteur inconnu" } else { &a }), apercu: i["thumburl"].as_str().unwrap_or("").into(), fichier: i["url"].as_str()?.into(), detail: format!("{} Mo", (i["size"].as_u64()? >> 20).max(1)) }))
    }).collect()).unwrap_or_default();
    l.sort_by_key(|i| i.0);
    (l.into_iter().map(|i| i.1).collect(), !v["continue"].is_null())
}
pub fn wallhaven(v: &Value) -> (Vec<Item>, bool) {
    let l = v["data"].as_array().map(|l| l.iter().filter_map(|e| {
        let id = e["id"].as_str()?;
        Some(Item { id: format!("wh-{id}"), titre: format!("Wallhaven {id}"), credit: format!("wallhaven.cc/w/{id}"), apercu: e["thumbs"]["large"].as_str().unwrap_or("").into(), fichier: e["path"].as_str()?.into(), detail: e["resolution"].as_str().unwrap_or("").replace('x', "×") })
    }).collect()).unwrap_or_default();
    (l, v["meta"]["current_page"].as_u64().unwrap_or(1) < v["meta"]["last_page"].as_u64().unwrap_or(1))
}
fn apercus(p: &Partage, l: Vec<Item>) {
    for i in l {
        if i.apercu.is_empty() { continue; }
        let b = if i.apercu.starts_with("https://") { octets(&i.apercu, 12 << 20).ok() } else { std::fs::read(&i.apercu).ok() };
        if let Some(v) = b.and_then(|b| unsafe { miniature(&b) }) { p.lock().unwrap().vig.insert(i.id, v); reveille(); }
    }
}
/// Image quelconque recadrée au format des vignettes.
unsafe fn miniature(b: &[u8]) -> Option<Img> {
    let w: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
    let s = w.CreateStream().ok()?;
    s.InitializeFromMemory(b).ok()?;
    let d = w.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?.GetFrame(0).ok()?;
    let (mut l, mut h) = (0, 0);
    d.GetSize(&mut l, &mut h).ok()?;
    if l == 0 || h == 0 { return None; }
    let (cw, ch) = if l * VIG.1 > h * VIG.0 { ((h * VIG.0 / VIG.1).max(1), h) } else { (l, (l * VIG.1 / VIG.0).max(1)) };
    let c = w.CreateBitmapClipper().ok()?;
    c.Initialize(&d, &WICRect { X: ((l - cw) / 2) as i32, Y: ((h - ch) / 2) as i32, Width: cw as i32, Height: ch as i32 }).ok()?;
    let e = w.CreateBitmapScaler().ok()?;
    e.Initialize(&c, VIG.0, VIG.1, WICBitmapInterpolationModeFant).ok()?;
    let v = w.CreateFormatConverter().ok()?;
    v.Initialize(&e, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).ok()?;
    let mut px = vec![0u8; (VIG.0 * VIG.1 * 4) as usize];
    v.CopyPixels(std::ptr::null(), VIG.0 * 4, &mut px).ok()?;
    for p in px.chunks_exact_mut(4) { p[3] = 255; }
    Some(Img { w: VIG.0, h: VIG.1, px })
}
const MAX: usize = 220 << 20;
/// Seuls ces serveurs peuvent fournir un fichier.
const SERVEURS: [&str; 7] = ["images-api.nasa.gov", "images-assets.nasa.gov", "commons.wikimedia.org", "upload.wikimedia.org", "wallhaven.cc", "w.wallhaven.cc", "th.wallhaven.cc"];
fn telecharge(p: &Partage, i: &Item) -> std::result::Result<String, String> {
    let mut u = i.fichier.clone();
    if u.contains("images-api.nasa.gov/asset/") {
        let v: Value = serde_json::from_slice(&octets(&u, 8 << 20)?).map_err(|_| "Réponse illisible")?;
        let l: Vec<String> = v["collection"]["items"].as_array().map(|l| l.iter().filter_map(|x| x["href"].as_str()).map(|s| s.replace("http://", "https://").replace(' ', "%20")).filter(|s| s.to_lowercase().ends_with(".mp4")).collect()).unwrap_or_default();
        u = ["~large.mp4", "~medium.mp4", "~orig.mp4", "~small.mp4"].iter().find_map(|f| l.iter().find(|x| x.to_lowercase().ends_with(f))).or(l.first()).cloned().ok_or("Pas de vidéo lisible pour celui-ci")?;
    }
    let e = u.split(['?', '#']).next().unwrap_or("").rsplit('.').next().unwrap_or("").to_lowercase();
    if !VIDEOS.contains(&e.as_str()) && !IMAGES.contains(&e.as_str()) { return Err("Type de fichier inattendu".into()); }
    let d = dossier().join("fonds");
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let n: String = i.id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).take(80).collect();
    let f = d.join(format!("{n}.{e}"));
    if f.is_file() { return Ok(f.display().to_string()); }
    let t = f.with_extension("part");
    let r = (|| -> std::result::Result<(), String> {
        use std::io::Write;
        let mut o = std::io::BufWriter::new(std::fs::File::create(&t).map_err(|e| e.to_string())?);
        let (mut n, mut dit) = (0usize, 0.0f32);
        flux(&u, MAX, |b, total| { n += b.len(); let k = if total > 0 { n as f32 / total as f32 } else { 0.0 }; if k - dit > 0.02 { dit = k; if let Some(c) = p.lock().unwrap().cours.get_mut(&i.id) { *c = k; } reveille(); } o.write_all(b).map_err(|e| e.to_string()) })?;
        o.flush().map_err(|e| e.to_string())
    })();
    if let Err(e) = r { let _ = std::fs::remove_file(&t); return Err(e); }
    std::fs::rename(&t, &f).map_err(|e| e.to_string())?;
    if !reconnu(&f.display().to_string()) { return Err("Type de fichier inattendu".into()); }
    Ok(f.display().to_string())
}
fn octets(u: &str, max: usize) -> std::result::Result<Vec<u8>, String> { let mut v = vec![]; flux(u, max, |b, _| { v.extend_from_slice(b); Ok(()) })?; Ok(v) }
/// Lecture HTTPS morceau par morceau.
fn flux(u: &str, max: usize, mut f: impl FnMut(&[u8], usize) -> std::result::Result<(), String>) -> std::result::Result<(), String> {
    let r = u.strip_prefix("https://").ok_or("Adresse non sûre")?;
    let (h, c) = r.split_once('/').ok_or("Adresse invalide")?;
    if !SERVEURS.contains(&h) { return Err(format!("Serveur inattendu : {h}")); }
    let mut chemin = format!("/{c}");
    let essai = std::env::var("ILOTS_WEB").ok().and_then(|p| p.parse::<u16>().ok());
    if essai.is_some() { chemin = format!("/{h}{chemin}"); }
    unsafe {
        let s = WinHttpOpen(w!("Ilots/0.9 (fonds d'ecran ; usage personnel)"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0);
        if s.is_null() { return Err("Réseau indisponible".into()); }
        let _ = WinHttpSetTimeouts(s, 6000, 6000, 10000, 20000);
        let c = match essai { Some(p) => WinHttpConnect(s, w!("127.0.0.1"), p, 0), None => WinHttpConnect(s, &HSTRING::from(h), 443, 0) };
        let q = WinHttpOpenRequest(c, w!("GET"), &HSTRING::from(&chemin), None, None, std::ptr::null(), if essai.is_some() { WINHTTP_OPEN_REQUEST_FLAGS(0) } else { WINHTTP_FLAG_SECURE });
        let r = (|| {
            let er = |e: Error| e.message();
            WinHttpSendRequest(q, None, None, 0, 0, 0).map_err(er)?;
            WinHttpReceiveResponse(q, std::ptr::null_mut()).map_err(er)?;
            let nb = |k: u32| { let (mut v, mut l) = (0u32, 4u32); WinHttpQueryHeaders(q, k | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut v as *mut _ as *mut _), &mut l, std::ptr::null_mut()).ok().map(|_| v) };
            let etat = nb(WINHTTP_QUERY_STATUS_CODE).unwrap_or(0);
            if etat != 200 { return Err(format!("Le site a répondu {etat}")); }
            let total = nb(WINHTTP_QUERY_CONTENT_LENGTH).unwrap_or(0) as usize;
            if total > max { return Err("Fichier trop gros".into()); }
            let (mut b, mut lus) = (vec![0u8; 65536], 0usize);
            loop {
                let mut n = 0u32;
                WinHttpReadData(q, b.as_mut_ptr() as _, b.len() as u32, &mut n).map_err(er)?;
                if n == 0 { break; }
                lus += n as usize;
                if lus > max { return Err("Fichier trop gros".into()); }
                f(&b[..n as usize], total)?;
            }
            if total > 0 && lus < total { return Err("Téléchargement interrompu".into()); }
            Ok(())
        })();
        for h in [q, c, s] { if !h.is_null() { let _ = WinHttpCloseHandle(h); } }
        r
    }
}
