//! Usages des IA. Chaque IA est un petit fichier JSON dans le dossier « ia » : en ajouter un suffit.
use super::VEILLE;
use crate::socle::{fichiers::*, formats::*};
use crate::systeme::installation::cree_raccourci;
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use serde::Deserialize;
use serde_json::{json, Value};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use windows::core::*;

#[derive(Deserialize, Clone, Default)]
#[serde(default)]
struct Plugin {
    nom: String, actif: bool, ordre: i32,
    /// Fichier JSON à lire (chemin relatif au dossier « ia », variables %NOM% acceptées)...
    fichier: String,
    /// ... ou commande à lancer, qui écrit du JSON.
    commande: Vec<String>, toutes_les_s: u64,
    limites: Vec<Limite>,
    /// Emplacement de la date du relevé dans le JSON.
    releve: String,
    ouvrir: String, aide: String,
    /// Petite ligne sous le nom.
    note: String,
    /// Compte les tokens dans l'historique local de Claude Code.
    tokens_claude_code: bool,
}
#[derive(Deserialize, Clone, Default)]
#[serde(default)]
struct Limite { nom: String, pourcent: String, remise_a_zero: String }
#[derive(Clone, Default, Debug)]
pub struct Fenetre { pub nom: String, pub pct: Option<f32>, pub raz: Option<i64> }
#[derive(Clone, Default, Debug)]
pub struct Usage {
    pub nom: String, pub fenetres: Vec<Fenetre>, pub releve: Option<i64>, pub tokens: Option<(u64, u64)>, pub ouvrir: String, pub aide: String,
    pub note: String
}
impl Usage {
    /// La limite la plus proche d'être atteinte.
    pub fn pire(&self) -> Option<f32> { self.fenetres.iter().filter_map(|f| f.pct).fold(None, |a: Option<f32>, b| Some(a.unwrap_or(0.0).max(b))) }
}
pub type Partage = Arc<Mutex<Vec<Usage>>>;
const CLAUDE: &str = r#"{
  "nom": "Claude",
  "actif": true,
  "ordre": 0,
  "fichier": "donnees/claude.json",
  "releve": "/releve",
  "limites": [
    { "nom": "5 heures", "pourcent": "/rate_limits/five_hour/used_percentage", "remise_a_zero": "/rate_limits/five_hour/resets_at" },
    { "nom": "7 jours", "pourcent": "/rate_limits/seven_day/used_percentage", "remise_a_zero": "/rate_limits/seven_day/resets_at" }
  ],
  "tokens_claude_code": true,
  "ouvrir": "https://claude.ai",
  "aide": "Lance Claude Code dans un terminal pour relever tes limites"
}
"#;
const EXEMPLE: &str = r#"{
  "nom": "Autre IA",
  "actif": false,
  "ordre": 10,
  "commande": ["powershell", "-NoProfile", "-File", "C:\\chemin\\mon-script.ps1"],
  "toutes_les_s": 300,
  "limites": [
    { "nom": "Aujourd'hui", "pourcent": "/jour/pourcent", "remise_a_zero": "/jour/fin" }
  ],
  "ouvrir": "https://exemple.com",
  "aide": "Passe actif à true. Le script doit écrire par exemple : {\"jour\":{\"pourcent\":42,\"fin\":1767225600}}"
}
"#;
/// Demande ses limites à Claude Code (« /usage »), sans envoyer de message à Claude.
/// Couvre tout le compte : chat, Cowork et Code.
fn releve_claude() {
    let d = dossier().join("ia").join("donnees");
    let local = claude_exe();
    let mut c = if local.exists() { std::process::Command::new(local) } else {
        let mut c = std::process::Command::new("cmd");
        c.args(["/d", "/c", "claude"]);
        c
    };
    // lancé dans notre dossier : aucun projet, donc aucun réglage de projet chargé
    let r = c.args(["-p", "/usage"]).current_dir(&d).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped()).creation_flags(0x0800_0000).spawn();
    let Ok(mut e) = r else { return };
    let t = Instant::now();
    loop {
        match e.try_wait() {
            Ok(None) if t.elapsed().as_secs() < 60 => std::thread::sleep(Duration::from_millis(200)),
            Ok(None) => { arbre_tue(e.id()); let _ = e.kill(); let _ = e.wait(); return; }
            _ => break
        }
    }
    let Ok(o) = e.wait_with_output() else { return };
    let txt = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    let _ = std::fs::write(d.join("usage-brut.txt"), &txt);
    let (cinq, sept) = lit_usage(&txt);
    if cinq.is_none() && sept.is_none() { return; }
    let f = d.join("claude.json");
    let ancien = lit_json(&f).unwrap_or(Value::Null);
    let mut rl = json!({});
    for (k, v) in [("five_hour", cinq), ("seven_day", sept)] {
        let Some((p, raz)) = v else { continue };
        rl[k] = json!({ "used_percentage": p });
        // heure de remise à zéro : celle du texte, sinon la dernière connue si elle est encore à venir
        let raz = raz.or(ancien["rate_limits"][k]["resets_at"].as_i64().filter(|r| *r > epoch()));
        if let Some(r) = raz { rl[k]["resets_at"] = json!(r); }
    }
    ecrit_atomique(&f, json!({ "releve": epoch(), "rate_limits": rl }).to_string().as_bytes());
}
/// « dec 25, 6:50pm (europe/paris) » ou « 6:50pm » en secondes. `ici` : (secondes, année, mois, jour, heure, minute, seconde) à l'heure locale.
fn reprise(t: &str, ici: (i64, i32, i32, i32, i32, i32, i32)) -> Option<i64> {
    let t = t.split('(').next()?.replace(',', " ").replace(" at ", " ");
    let mots: Vec<&str> = t.split_whitespace().collect();
    let (mut mois, mut jour, mut heure) = (None, None, None);
    for m in &mots {
        if let Some(i) = [
            "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"
        ].iter().position(|x| m.starts_with(x)) { mois = Some(i as i32 + 1); }
        else if let Some((h, pm)) = m.strip_suffix("pm").map(|h| (h, true)).or(m.strip_suffix("am").map(|h| (h, false))) {
            let (h, mi) = h.split_once(':').unwrap_or((h, "0"));
            heure = Some((h.parse::<i32>().ok()? % 12 + if pm { 12 } else { 0 }, mi.parse::<i32>().ok()?));
        } else if let Ok(j) = m.parse::<i32>() { if (1..=31).contains(&j) { jour = Some(j); } }
    }
    let (sec, a, mo, j, h, mi, s) = ici;
    let (hh, mm) = heure?;
    let (m2, j2) = (mois.unwrap_or(mo), jour.unwrap_or(j));
    // en décembre, une reprise en janvier tombe l'année suivante
    let a2 = if m2 < mo - 6 { a + 1 } else { a };
    let mut d = (jours_civils(a2, m2, j2) - jours_civils(a, mo, j)) * 86400 + ((hh - h) * 3600 + (mm - mi) * 60 - s) as i64;
    if jour.is_none() && d < 0 { d += 86400; }
    Some(sec + d)
}
/// Lit « Current session: 42% used » et « Current week (all models): 63% used », avec ou sans heure de reprise.
fn lit_usage(t: &str) -> (Option<(f64, Option<i64>)>, Option<(f64, Option<i64>)>) {
    let (mut cinq, mut sept, mut titre) = (None, None, 0);
    for l in t.lines() {
        let b = l.to_lowercase();
        if b.contains("session") || b.contains("5-hour") || b.contains("five-hour") { titre = 1; }
        else if b.contains("week") || b.contains("7-day") {
            titre = if b.contains("opus") || b.contains("sonnet") || b.contains("haiku") || b.contains("fable") { 0 } else { 2 };
        }
        let Some(i) = b.find('%') else { continue };
        let d = b[..i].rfind(|c: char| !(c.is_ascii_digit() || c == '.')).map(|x| x + b[x..].chars().next().map(|c| c.len_utf8()).unwrap_or(1)).unwrap_or(0);
        let Ok(mut p) = b[d..i].parse::<f64>() else { continue };
        if b[i..].contains("left") || b[i..].contains("remaining") { p = 100.0 - p; }
        let raz = b.find("resets ").and_then(|i| reprise(&b[i + 7..], crate::socle::formats::heure_locale()));
        match titre { 1 if cinq.is_none() => cinq = Some((p, raz)), 2 if sept.is_none() => sept = Some((p, raz)), _ => {} }
    }
    (cinq, sept)
}
/// Minutes entre deux demandes à Claude Code ; 0 : jamais.
static MINUTES: AtomicU64 = AtomicU64::new(0);
pub fn cadence(minutes: u64) { MINUTES.store(minutes, Relaxed); }
pub fn demarre(reveil: impl Fn() + Send + 'static) -> Partage {
    let d = dossier().join("ia");
    for (n, c) in [("claude.json", CLAUDE), ("exemple.json", EXEMPLE)] { let f = d.join(n); if !f.exists() { let _ = std::fs::write(f, c); } }
    let p: Partage = Default::default();
    let q = p.clone();
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(45));
        let mut dernier: Option<Instant> = None;
        loop {
            // relue à chaque tour : « Relire les réglages » s'applique sans redémarrer
            let m = MINUTES.load(Relaxed);
            if m > 0 && VEILLE.mesures() && dernier.is_none_or(|t| t.elapsed().as_secs() >= m.max(5) * 60) { releve_claude(); dernier = Some(Instant::now()); }
            std::thread::sleep(Duration::from_secs(30));
        }
    });
    std::thread::spawn(move || {
        let mut cmds: HashMap<String, (Instant, Value, i64)> = HashMap::new();
        let mut hist = Historique::default();
        let mut signales = HashSet::new();
        loop {
            if VEILLE.mesures() {
                let l = tout(&d, &mut cmds, &mut hist, &mut signales);
                *q.lock().unwrap() = l;
                reveil();
            }
            std::thread::sleep(Duration::from_secs(10));
        }
    });
    p
}
fn etend(s: &str) -> String {
    let mut o = String::new();
    let mut l = s.split('%');
    o.push_str(l.next().unwrap_or(""));
    while let Some(n) = l.next() {
        match (l.next(), std::env::var(n)) {
            (Some(r), Ok(v)) => { o.push_str(&v); o.push_str(r); }
            (Some(r), _) => { o.push('%'); o.push_str(n); o.push('%'); o.push_str(r); }
            _ => { o.push('%'); o.push_str(n); }
        }
    }
    o
}
fn json_txt(s: &str) -> Option<Value> { serde_json::from_str(s.trim_start_matches('\u{feff}').trim()).ok() }
fn nombre(v: Option<&Value>) -> Option<f64> { v.and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim_end_matches('%').trim().parse().ok()))) }
fn tout(d: &Path, cmds: &mut HashMap<String, (Instant, Value, i64)>, hist: &mut Historique, sig: &mut HashSet<String>) -> Vec<Usage> {
    let mut l: Vec<(i32, Usage)> = vec![];
    let Ok(rd) = std::fs::read_dir(d) else { return vec![] };
    for f in rd.flatten().map(|e| e.path()).filter(|p| p.extension().map(|e| e == "json").unwrap_or(false)) {
        let cle = f.display().to_string();
        let Some(t) = std::fs::read_to_string(&f).ok() else { continue };
        let pl: Plugin = match serde_json::from_str(t.trim_start_matches('\u{feff}')) {
            Ok(x) => x,
            Err(e) => { if sig.insert(cle.clone()) { journal(&format!("plugin IA illisible {cle} : {e}")); } continue }
        };
        if !pl.actif { continue; }
        let (v, vu) = if !pl.fichier.is_empty() {
            let p = d.join(etend(&pl.fichier));
            let mt = std::fs::metadata(&p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64);
            (lit_json(&p), mt)
        } else if !pl.commande.is_empty() {
            let frais = cmds.get(&cle).map(|c| c.0.elapsed().as_secs() < pl.toutes_les_s.max(30)).unwrap_or(false);
            if !frais {
                match execute(&pl.commande) {
                    Some(v) => { cmds.insert(cle.clone(), (Instant::now(), v, epoch())); }
                    // en échec, on garde l'ancien relevé avec sa vraie date
                    None => {
                        let (v, t) = cmds.get(&cle).map(|c| (c.1.clone(), c.2)).unwrap_or((Value::Null, 0));
                        cmds.insert(cle.clone(), (Instant::now(), v, t));
                    }
                }
            }
            let c = &cmds[&cle];
            ((!c.1.is_null()).then(|| c.1.clone()), (c.2 > 0).then_some(c.2))
        } else { (None, None) };
        let mut u = Usage { nom: pl.nom.clone(), ouvrir: pl.ouvrir.clone(), aide: pl.aide.clone(),
            note: if pl.note.is_empty() && pl.tokens_claude_code { "Chat, Cowork et Code réunis".into() } else { pl.note.clone() }, ..Default::default() };
        if let Some(v) = &v {
            u.releve = nombre(v.pointer(&pl.releve).filter(|_| !pl.releve.is_empty())).map(|x| x as i64).or(vu);
            for li in &pl.limites {
                let raz = nombre(v.pointer(&li.remise_a_zero).filter(|_| !li.remise_a_zero.is_empty())).map(|x| if x > 1e11 { x / 1000.0 } else { x } as i64);
                // limite déjà remise à zéro depuis le relevé : l'ancien pourcentage ne vaut plus rien
                let pct = nombre(v.pointer(&li.pourcent)).map(|x| x as f32).filter(|_| raz.map(|r| r > epoch()).unwrap_or(true));
                if pct.is_some() || raz.is_some() { u.fenetres.push(Fenetre { nom: li.nom.clone(), pct, raz }); }
            }
        }
        if pl.tokens_claude_code { u.tokens = hist.jour(); }
        l.push((pl.ordre, u));
    }
    l.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.nom.cmp(&b.1.nom)));
    l.into_iter().map(|x| x.1).collect()
}
/// Arrête un programme et tout ce qu'il a lancé.
fn arbre_tue(pid: u32) {
    let _ = std::process::Command::new("taskkill").args(["/T", "/F", "/PID", &pid.to_string()]).creation_flags(0x0800_0000)
        .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
}
fn execute(c: &[String]) -> Option<Value> {
    let mut e = std::process::Command::new(etend(&c[0])).args(c[1..].iter().map(|a| etend(a)))
        .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null())
        .creation_flags(0x0800_0000).spawn().ok()?;
    let mut so = e.stdout.take()?;
    let fini = Arc::new(AtomicBool::new(false));
    let f2 = fini.clone();
    let lect = std::thread::spawn(move || { let mut s = String::new(); let _ = so.read_to_string(&mut s); f2.store(true, Relaxed); s });
    let t = Instant::now();
    while !fini.load(Relaxed) {
        if t.elapsed().as_secs() > 20 { arbre_tue(e.id()); let _ = e.kill(); let _ = e.wait(); return None; }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = e.wait();
    json_txt(&lect.join().ok()?)
}
/// Lecture incrémentale de l'historique de Claude Code (terminal et VS Code) : seules les nouvelles lignes sont relues.
#[derive(Default)]
struct Historique { fich: HashMap<PathBuf, u64>, msg: HashMap<String, (i64, u64, u64)>, passe: Option<Instant>, res: Option<(u64, u64)> }
impl Historique {
    /// Tokens envoyés et reçus sur les dernières 24 heures.
    fn jour(&mut self) -> Option<(u64, u64)> {
        if self.passe.map(|p| p.elapsed().as_secs() < 60).unwrap_or(false) { return self.res; }
        self.passe = Some(Instant::now());
        let base = dossier_claude_code().join("projects");
        if !base.is_dir() { return None; }
        let lim = epoch() - 86400;
        let mut pile = vec![base];
        while let Some(d) = pile.pop() {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let p = e.path();
                let Ok(m) = e.metadata() else { continue };
                if m.is_dir() { pile.push(p); continue; }
                if p.extension().map(|x| x != "jsonl").unwrap_or(true) { continue; }
                let mt = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0);
                if mt >= lim { self.lit(&p, m.len()); }
            }
        }
        self.msg.retain(|_, v| v.0 >= lim);
        self.res = Some(self.msg.values().fold((0, 0), |a, v| (a.0 + v.1, a.1 + v.2)));
        self.res
    }
    fn lit(&mut self, p: &Path, taille: u64) {
        use std::io::{Seek, SeekFrom};
        let deb = self.fich.get(p).copied().filter(|d| *d <= taille).unwrap_or(0);
        if deb == taille { return; }
        let Ok(mut f) = std::fs::File::open(p) else { return };
        if f.seek(SeekFrom::Start(deb)).is_err() { return; }
        let mut r = std::io::BufReader::new(f);
        let mut pos = deb;
        let mut b = vec![];
        loop {
            b.clear();
            match r.read_until(b'\n', &mut b) { Ok(n) if n > 0 && b.ends_with(b"\n") => pos += n as u64, _ => break }
            if !b.windows(7).any(|w| w == b"\"usage\"") { continue; }
            let Ok(v) = serde_json::from_slice::<Value>(&b) else { continue };
            let Some(u) = v.pointer("/message/usage") else { continue };
            let Some(t) = v["timestamp"].as_str().and_then(iso) else { continue };
            let n = |k: &str| u[k].as_u64().unwrap_or(0);
            // une même réponse est écrite sur plusieurs lignes : on garde le plus grand décompte
            let id = format!("{}{}", v.pointer("/message/id").and_then(|x| x.as_str()).unwrap_or(""), v["requestId"].as_str().unwrap_or(""));
            let id = if id.is_empty() { format!("{}{}", p.display(), pos) } else { id };
            let e = self.msg.entry(id).or_insert((t, 0, 0));
            e.1 = e.1.max(n("input_tokens") + n("cache_creation_input_tokens"));
            e.2 = e.2.max(n("output_tokens"));
        }
        self.fich.insert(p.into(), pos);
    }
}
/// « 2026-12-25T13:40:00.000Z » en secondes.
fn iso(s: &str) -> Option<i64> {
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let (a, m, j) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    Some(jours_civils(a as i32, m as i32, j as i32) * 86400 + n(11, 13)? * 3600 + n(14, 16)? * 60 + n(17, 19)?)
}
/// Mode « ligne d'état » : Claude Code nous envoie son JSON, on garde les limites et on affiche une ligne.
pub fn ligne_etat() {
    let mut s = String::new();
    let _ = std::io::stdin().read_to_string(&mut s);
    let v = json_txt(&s).unwrap_or(Value::Null);
    let mut o = v.pointer("/model/display_name").and_then(|x| x.as_str()).unwrap_or("Claude").to_string();
    if let Some(r) = v.get("rate_limits").filter(|r| r.is_object()) {
        ecrit_atomique(&dossier().join("ia").join("donnees").join("claude.json"), json!({ "releve": epoch(), "rate_limits": r }).to_string().as_bytes());
        for (k, n) in [("five_hour", "5 h"), ("seven_day", "7 j")] {
            if let Some(p) = r[k]["used_percentage"].as_f64() { o.push_str(&format!("  ·  {n} : {p:.0} %")); }
        }
    }
    let _ = writeln!(std::io::stdout(), "{o}");
}
/// Branche la ligne d'état dans les réglages de Claude Code, sans jamais remplacer une ligne existante.
pub fn branche_claude() -> std::result::Result<String, String> {
    let p = dossier_claude_code();
    let f = p.join("settings.json");
    let mut v = match std::fs::read_to_string(&f) {
        Ok(s) => json_txt(&s).ok_or("Le fichier settings.json de Claude Code ne se lit pas. Rien n’a été changé.")?,
        Err(_) => json!({})
    };
    let exe = std::env::current_exe().map_err(|e| e.to_string())?.display().to_string().replace('\\', "/");
    if let Some(c) = v["statusLine"]["command"].as_str() {
        return if c.contains("ilots.exe") { Ok("Claude Code est déjà branché.".into()) } else {
            Err("Claude Code a déjà une ligne d’état personnalisée. Je ne l’ai pas remplacée.".into())
        };
    }
    if !v.is_object() { return Err("Le fichier settings.json de Claude Code a un format inattendu. Rien n’a été changé.".into()); }
    if f.exists() { std::fs::copy(&f, p.join("settings.avant-ilots.json")).map_err(|e| e.to_string())?; }
    v["statusLine"] = json!({ "type": "command", "command": format!("\"{exe}\" --ligne-etat") });
    std::fs::create_dir_all(&p).map_err(|e| e.to_string())?;
    ecrit_atomique(&f, serde_json::to_string_pretty(&v).unwrap().as_bytes());
    Ok("C’est branché. Les limites s’afficheront après ta prochaine réponse de Claude Code dans un terminal.".into())
}
/// Retire notre ligne d'état, et seulement la nôtre.
pub fn debranche_claude() {
    let p = dossier_claude_code().join("settings.json");
    let Some(mut v) = std::fs::read_to_string(&p).ok().and_then(|s| json_txt(&s)) else { return };
    if v["statusLine"]["command"].as_str().map(|c| c.contains("ilots.exe")).unwrap_or(false) {
        v.as_object_mut().unwrap().shift_remove("statusLine");
        ecrit_atomique(&p, serde_json::to_string_pretty(&v).unwrap().as_bytes());
    }
}
/// Programme et arguments qui ouvrent un terminal avec Claude Code dedans.
pub fn commande_claude(dossier: &str) -> (String, String) {
    let v = |n: &str| std::env::var(n).unwrap_or_default();
    let d = if dossier.is_empty() || !std::path::Path::new(dossier).is_dir() { v("USERPROFILE") } else { dossier.trim_end_matches('\\').to_string() };
    let cmd = format!("{}\\System32\\cmd.exe", v("WINDIR"));
    let wt = format!("{}\\Microsoft\\WindowsApps\\wt.exe", v("LOCALAPPDATA"));
    // passe par cmd : PowerShell refuse parfois les scripts installés par npm. Le terminal reste ouvert à la sortie.
    if std::fs::symlink_metadata(&wt).is_ok() { (wt, format!("-d \"{d}\" \"{cmd}\" /k claude")) } else { (cmd, format!("/k cd /d \"{d}\" && claude")) }
}
/// Pose « Claude Code » sur le Bureau.
pub unsafe fn raccourci_claude(dossier: &str) {
    let r = (|| -> Result<()> {
        let b = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None)?;
        let f = std::path::PathBuf::from(b.to_string().unwrap_or_default()).join("Claude Code.lnk");
        CoTaskMemFree(Some(b.0 as _));
        if f.exists() { return Ok(()); }
        let (e, a) = commande_claude(dossier);
        // l'icône de Claude Code si on la trouve, sinon celle du terminal
        let ic = claude_exe();
        let ic = ic.exists().then(|| ic.display().to_string());
        cree_raccourci(&f, &e, &a, "Ouvre un terminal et lance Claude Code", ic.as_deref())
    })();
    if let Err(e) = r { journal(&format!("raccourci Claude Code non créé : {e}")); }
}

#[cfg(test)]
mod tests {
    use super::*;
    // lundi 28 décembre 2026, 14 h 07
    const ICI: (i64, i32, i32, i32, i32, i32, i32) = (1_000_000, 2026, 12, 28, 14, 7, 0);
    #[test]
    fn heures_de_reprise() {
        assert_eq!(reprise("3pm", ICI), Some(1_000_000 + 53 * 60));
        // déjà passée aujourd'hui : c'est demain
        assert_eq!(reprise("1pm", ICI), Some(1_000_000 + 86400 - 67 * 60));
        // en décembre, janvier est l'année prochaine
        assert_eq!(reprise("jan 2 at 2:07pm", ICI), Some(1_000_000 + 5 * 86400));
    }
    #[test]
    fn dates_iso() { assert_eq!(iso("1970-01-02T01:02:03.000Z"), Some(86400 + 3723)); assert_eq!(iso("2026-12-31T00:00:00Z"), Some(20818 * 86400)); }
    #[test]
    fn pourcentages() {
        let (a, b) = lit_usage("Current session: 42% used\nCurrent week (all models): 63% used\nCurrent week (Opus): 9% used");
        assert_eq!((a.map(|x| x.0), b.map(|x| x.0)), (Some(42.0), Some(63.0)));
        assert_eq!(lit_usage("5-hour limit: 80% left").0.map(|x| x.0), Some(20.0));
    }
}
