//! Ce qui a servi récemment : applis, dossiers, fichiers. Lu dans ce que Windows garde déjà, plus un petit relevé d'Îlots.
use crate::applis::{hs_chemin, meme_appli};
use crate::config::{dossier, ecrit_atomique, Epingle};
use crate::util::{epoch, hs};
use std::collections::{BTreeMap, HashMap};
use std::os::windows::fs::MetadataExt;
use std::sync::Mutex;
use windows::core::*;
use windows::Win32::System::Registry::*;

#[derive(Default, Clone)]
pub struct Recents { pub applis: Vec<Epingle>, pub dossiers: Vec<(Epingle, i64)>, pub fichiers: Vec<(Epingle, i64)>, pub lu: bool }

/// Dernière utilisation vue par Îlots : identifiant ou programme, puis heure.
static VUES: Mutex<Option<(BTreeMap<String, i64>, i64)>> = Mutex::new(None);
fn charge() -> (BTreeMap<String, i64>, i64) {
    (std::fs::read(dossier().join("recents.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default(), 0)
}
/// L'appli au premier plan sert en ce moment. Écrit sur le disque au plus toutes les dix minutes.
pub fn note(e: &Epingle) {
    let cle = if e.aumid.is_empty() { &e.exe } else { &e.aumid }.to_lowercase();
    if cle.is_empty() { return; }
    let mut v = VUES.lock().unwrap();
    let (m, ecrit) = v.get_or_insert_with(charge);
    let neuve = m.insert(cle, epoch()).is_none();
    if neuve || epoch() - *ecrit > 600 {
        *ecrit = epoch();
        while m.len() > 60 { let Some(k) = m.iter().min_by_key(|x| x.1).map(|x| x.0.clone()) else { break }; m.remove(&k); }
        if let Ok(s) = serde_json::to_vec_pretty(m) { ecrit_atomique(&dossier().join("recents.json"), &s); }
    }
}
/// Heure de Windows (centaines de nanosecondes depuis 1601) en secondes depuis 1970.
fn secondes(t: u64) -> i64 { (t / 10_000_000) as i64 - 11_644_473_600 }

/// Historique de lancement de l'Explorateur : identifiant de l'appli, dernière utilisation.
unsafe fn userassist() -> HashMap<String, i64> {
    let mut v = HashMap::new();
    let mut k = HKEY::default();
    if RegOpenKeyExW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\UserAssist\\{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}\\Count"), None, KEY_READ, &mut k).is_err() { return v; }
    for i in 0.. {
        let mut n = [0u16; 1024];
        let mut ln = n.len() as u32;
        let mut d = [0u8; 256];
        let mut ld = d.len() as u32;
        let r = RegEnumValueW(k, i, Some(PWSTR(n.as_mut_ptr())), &mut ln, None, None, Some(d.as_mut_ptr()), Some(&mut ld));
        if r.0 == 234 { continue; }
        if r.is_err() { break; }
        if ld < 68 { continue; }
        let t = u64::from_le_bytes(d[60..68].try_into().unwrap());
        if t == 0 { continue; }
        // noms légèrement brouillés par Windows (ROT13)
        let nom: String = String::from_utf16_lossy(&n[..ln as usize]).chars().map(|c| match c { 'a'..='z' => ((c as u8 - b'a' + 13) % 26 + b'a') as char, 'A'..='Z' => ((c as u8 - b'A' + 13) % 26 + b'A') as char, c => c }).collect();
        v.insert(nom.to_lowercase(), secondes(t));
    }
    let _ = RegCloseKey(k);
    v
}

pub unsafe fn lit(catalogue: &[Epingle], epingles: &[Epingle]) -> Recents {
    let mut h = userassist();
    for (k, t) in VUES.lock().unwrap().get_or_insert_with(charge).0.iter() { let e = h.entry(k.clone()).or_default(); *e = (*e).max(*t); }
    let mut a: Vec<(i64, &Epingle)> = catalogue.iter().filter_map(|e| {
        // déjà visible dans les épingles, juste au-dessus
        if epingles.iter().any(|p| meme_appli(p, e)) { return None; }
        let t = [&e.aumid, &e.exe].iter().filter(|x| !x.is_empty()).filter_map(|x| h.get(&x.to_lowercase())).max()?;
        Some((*t, e))
    }).collect();
    a.sort_by_key(|x| -x.0);
    let mut applis: Vec<Epingle> = vec![];
    for (_, e) in a { if applis.len() < 8 && !applis.iter().any(|x| x.nom == e.nom) { applis.push(e.clone()); } }

    // raccourcis que Windows pose à chaque ouverture de fichier ou de dossier
    let mut l: Vec<(i64, std::path::PathBuf)> = std::env::var_os("APPDATA").and_then(|d| std::fs::read_dir(std::path::Path::new(&d).join("Microsoft\\Windows\\Recent")).ok()).map(|r| r.flatten()
        .filter(|e| e.path().extension().map(|x| x.eq_ignore_ascii_case("lnk")).unwrap_or(false))
        .filter_map(|e| Some((secondes(e.metadata().ok()?.last_write_time()), e.path()))).collect()).unwrap_or_default();
    l.sort_by_key(|x| -x.0);
    let (mut d, mut f): (Vec<(Epingle, i64)>, Vec<(Epingle, i64)>) = (vec![], vec![]);
    let ajoute = |v: &mut Vec<(Epingle, i64)>, p: &std::path::Path, t: i64| {
        let c = p.to_string_lossy().trim_end_matches('\\').to_string();
        let Some(n) = p.file_name().map(|n| n.to_string_lossy().into_owned()) else { return };
        if let Some(x) = v.iter_mut().find(|x| x.0.chemin.eq_ignore_ascii_case(&c)) { x.1 = x.1.max(t); return; }
        v.push((Epingle { nom: n, chemin: c, ..Default::default() }, t));
    };
    let maison = std::env::var("USERPROFILE").unwrap_or_default().to_lowercase();
    for (t, p) in l.into_iter().take(70) {
        let Some(c) = hs_chemin(&hs(&p.to_string_lossy())) else { continue };
        // un partage réseau absent ferait attendre longtemps : on s'en tient aux disques du PC
        if c.get(1..3) != Some(":\\") || c.to_lowercase().contains("\\appdata\\") { continue; }
        let q = std::path::Path::new(&c);
        let Ok(m) = std::fs::metadata(q) else { continue };
        if m.is_dir() { ajoute(&mut d, q, t); continue; }
        ajoute(&mut f, q, t);
        // le dossier d'un fichier ouvert compte aussi, sauf le dossier personnel lui-même
        if let Some(pa) = q.parent().filter(|x| x.parent().is_some() && x.to_string_lossy().to_lowercase() != maison) { ajoute(&mut d, pa, t); }
    }
    d.sort_by_key(|x| -x.1); f.sort_by_key(|x| -x.1);
    d.truncate(8); f.truncate(8);
    Recents { applis, dossiers: d, fichiers: f, lu: true }
}
/// « à l'instant », « 12 min », « hier », « 3 j »…
pub fn depuis(t: i64) -> String {
    let s = (epoch() - t).max(0);
    if s < 60 { "à l'instant".into() } else if s < 3600 { format!("{} min", s / 60) } else if s < 86400 { format!("{} h", s / 3600) } else if s < 172_800 { "hier".into() } else if s < 30 * 86400 { format!("{} j", s / 86400) } else { format!("{} mois", s / (30 * 86400)) }
}
