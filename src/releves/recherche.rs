//! Ce que cherche le lanceur : noms de fichiers, pages de Paramètres, applis et fichiers récents.
use crate::socle::{config::Epingle, fichiers::*, formats::*};
use crate::applis::*;
use std::collections::{BTreeMap, HashMap};
use std::os::windows::fs::MetadataExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::System::Registry::*;
use windows::core::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Genre { Appli, Reglage, Fichier, Dossier }
pub fn section(g: Genre) -> u8 { match g { Genre::Appli => 0, Genre::Reglage => 1, _ => 2 } }
#[derive(Clone, Debug)]
pub struct Trouvaille { pub genre: Genre, pub ep: Epingle, pub detail: String }
struct Entree { parent: u32, nom: Box<str>, norme: Box<str>, date: u64, dossier: bool }
#[derive(Default)]
pub struct Index { dossiers: Vec<String>, l: Vec<Entree>, pub fini: bool,
    /// Dernière recherche : texte, taille de l'index à ce moment, et noms retenus.
    avant: (String, usize, Vec<u32>) }
pub type Partage = Arc<Mutex<Index>>;
/// Numéro du relevé en cours : en lancer un autre, ou fermer, arrête le précédent.
static TOUR: AtomicU32 = AtomicU32::new(0);
const MAX: usize = 300_000;
/// Dossiers de programmation ou de service : des dizaines de milliers de fichiers que personne ne cherche.
fn ignore(n: &str) -> bool {
    n.starts_with('.') || n.starts_with('$') || matches!(
        n,
        "appdata" | "node_modules" | "target" | "__pycache__" | "venv" | "env" | "site-packages" | "anaconda3" | "miniconda3" | "application data" | "local settings" | "intelgraphicsprofiles"
    )
}
/// Rendre trois cent mille noms à Windows prend du temps : un fil s'en charge.
fn vide(p: &Partage) { let v = std::mem::take(&mut *p.lock().unwrap()); if v.l.len() > 2000 { std::thread::spawn(move || drop(v)); } }
pub fn oublie(p: &Partage) { TOUR.fetch_add(1, Relaxed); vide(p); }
/// Relève les noms sous le dossier personnel, des plus proches aux plus profonds.
pub fn releve(p: &Partage, reveil: impl Fn() + Send + 'static) {
    let tour = TOUR.fetch_add(1, Relaxed) + 1;
    vide(p);
    let p = p.clone();
    std::thread::spawn(move || {
        let Some(maison) = std::env::var_os("USERPROFILE").map(PathBuf::from) else { return };
        let mut file = std::collections::VecDeque::from([(maison, 0)]);
        let mut dit = Instant::now();
        while let Some((d, prof)) = file.pop_front() {
            if TOUR.load(Relaxed) != tour { return; }
            let Ok(l) = std::fs::read_dir(&d) else { continue };
            let mut v = vec![];
            for e in l.flatten() {
                // sur Windows, ces informations viennent avec la liste : aucun fichier n'est ouvert, même dans le nuage
                let Ok(m) = e.metadata() else { continue };
                let nom = e.file_name().to_string_lossy().into_owned();
                let norme = sans_accent(&nom);
                if m.file_attributes() & 6 != 0 || ignore(&norme) { continue; }
                // les jonctions renvoient ailleurs, parfois en boucle
                if m.file_type().is_symlink() { continue; }
                if m.is_dir() && prof < 9 { file.push_back((e.path(), prof + 1)); }
                v.push(Entree { parent: 0, nom: nom.into(), norme: norme.into(), date: m.last_write_time(), dossier: m.is_dir() });
            }
            let mut i = p.lock().unwrap();
            if TOUR.load(Relaxed) != tour { return; }
            let n = i.dossiers.len() as u32;
            i.dossiers.push(d.to_string_lossy().into_owned());
            i.l.extend(v.into_iter().map(|e| Entree { parent: n, ..e }));
            let plein = i.l.len() > MAX;
            drop(i);
            if plein { break; }
            if dit.elapsed() > Duration::from_millis(400) { dit = Instant::now(); reveil(); }
        }
        let mut i = p.lock().unwrap();
        if TOUR.load(Relaxed) == tour { i.fini = true; drop(i); reveil(); }
    });
}
/// 0 : le nom exact. 1 : commence par. 2 : un mot commence par. 3 : contient. None : absent.
fn rang(norme: &str, f: &str) -> Option<u8> {
    if !f.split_whitespace().all(|m| norme.contains(m)) { return None; }
    let nu = norme.rsplit_once('.').map(|x| x.0).unwrap_or(norme);
    if norme == f || nu == f { return Some(0); }
    if norme.starts_with(f) { return Some(1); }
    let debut = |m: &str| norme.match_indices(m).any(|(i, _)| i == 0 || !norme[..i].chars().next_back().unwrap().is_alphanumeric());
    Some(if f.split_whitespace().all(debut) { 2 } else { 3 })
}
/// Résultats groupés par genre, le groupe le plus pertinent d'abord. `place` : nombre de lignes au total.
pub fn trouve(texte: &str, applis: &[Epingle], idx: &Partage, place: usize) -> Vec<Trouvaille> {
    let f = sans_accent(texte.trim());
    if f.is_empty() { return vec![]; }
    let mut a: Vec<(u8, usize, Trouvaille)> = applis.iter().filter_map(|e| Some((
        rang(&sans_accent(&e.nom), &f)?, e.nom.len(), Trouvaille { genre: Genre::Appli, ep: e.clone(), detail: "Appli".into() }
    ))).collect();
    a.sort_by_key(|x| (x.0, x.1));
    let mut r: Vec<(u8, usize, Trouvaille)> = REGLAGES.iter().filter_map(|(n, c, m)| {
        let nom = sans_accent(n);
        // un mot-clé ne vaut que par son début : « son » ne doit pas trouver « personnalisation »
        let q = rang(&nom, &f).filter(|q| *q < 3).or_else(|| (f.len() > 1 && m.split(' ').any(|k| k.starts_with(&f))).then_some(2))?;
        Some((
            q, nom.len(),
            Trouvaille {
                genre: Genre::Reglage,
                ep: Epingle {
                    nom: n.to_string(), chemin: if c.contains('.') || c.contains(':') { c.to_string() } else { format!("ms-settings:{c}") },
                    ..Default::default()
                },
                detail: "Paramètres Windows".into()
            }
        ))
    }).collect();
    r.sort_by_key(|x| (x.0, x.1));
    let mut i = idx.lock().unwrap();
    let i = &mut *i;
    // une seule lettre donnerait des milliers de fichiers au hasard
    let mut d: Vec<(u8, u64, usize)> = if f.chars().count() < 2 { vec![] } else { 
        let total = i.l.len();
        // une lettre de plus : seuls les noms déjà retenus peuvent convenir, et ceux arrivés depuis
        let suite = !i.avant.0.is_empty() && f.starts_with(&i.avant.0) && i.avant.1 <= total;
        let essai = |n: usize| { let e = &i.l[n]; Some((rang(&e.norme, &f)?, u64::MAX - e.date, n)) };
        let v: Vec<_> = if suite {
            i.avant.2.iter().map(|n| *n as usize).chain(i.avant.1..total).filter_map(essai).collect()
        } else { (0..total).filter_map(essai).collect() };
        i.avant = (f.clone(), total, v.iter().map(|x| x.2 as u32).collect());
        v
    };
    let n = 6.min(d.len());
    if n > 0 && n < d.len() { d.select_nth_unstable(n); }
    d.truncate(n);
    d.sort();
    let maison = std::env::var("USERPROFILE").unwrap_or_default();
    let d: Vec<(u8, usize, Trouvaille)> = d.into_iter().map(|(q, _, n)| {
        let e = &i.l[n];
        let p = &i.dossiers[e.parent as usize];
        let court = p.strip_prefix(&maison).map(|x| x.trim_start_matches('\\').replace('\\', " › ")).filter(|x| !x.is_empty())
            .unwrap_or("Dossier personnel".into());
        (
            q, 0,
            Trouvaille {
                genre: if e.dossier { Genre::Dossier } else { Genre::Fichier },
                ep: Epingle { nom: e.nom.to_string(), chemin: format!("{}\\{}", p.trim_end_matches('\\'), e.nom), ..Default::default() },
                detail: court
            }
        )
    }).collect();
    a.truncate(4); r.truncate(3);
    let mut g: Vec<_> = [a, r, d].into_iter().filter(|g| !g.is_empty()).collect();
    g.sort_by_key(|g| g[0].0);
    // sur un petit écran, chaque groupe cède des lignes à son tour
    while g.iter().map(|x| x.len()).sum::<usize>() > place { let Some(m) = g.iter_mut().max_by_key(|x| x.len()) else { break }; m.pop(); }
    g.into_iter().flatten().map(|x| x.2).collect()
}
/// Nom affiché, page de Paramètres (ou commande), mots-clés sans accent.
const REGLAGES: &[(&str, &str, &str)] = &[
    ("Wi-Fi", "network-wifi", "wifi reseau internet"), ("Réseau et Internet", "network", "connexion ethernet"), ("VPN", "network-vpn", ""),
    ("Mode avion", "network-airplanemode", ""), ("Point d'accès mobile", "network-mobilehotspot", "partage hotspot"),
    ("Bluetooth et appareils", "bluetooth", "ecouteurs casque manette"), ("Souris", "mousetouchpad", "curseur vitesse"),
    ("Pavé tactile", "devices-touchpad", "touchpad"), ("Imprimantes et scanners", "printers", "impression"), ("Caméras", "camera", "webcam"),
    ("Affichage", "display", "ecran resolution luminosite echelle moniteur hdr"), ("Graphiques", "display-advancedgraphics", "gpu carte"),
    ("Éclairage nocturne", "nightlight", "lumiere bleue"), ("Son", "sound", "audio volume micro haut-parleur sortie"),
    ("Mélangeur de volume", "apps-volume", "audio mixeur"),
    ("Notifications", "notifications", "alertes"), ("Ne pas déranger", "quiethours", "concentration"),
    ("Alimentation et batterie", "powersleep", "veille energie autonomie"), ("Stockage", "storagesense", "disque espace nettoyage"),
    ("Multitâche", "multitasking", "fenetres snap bureaux"), ("Presse-papiers", "clipboard", "copier coller historique"),
    ("Informations système", "about", "pc version specifications nom processeur"), ("Mise à jour Windows", "windowsupdate", "update"),
    ("Récupération", "recovery", "reinitialiser restaurer"), ("Activation", "activation", "licence cle"),
    ("Résolution des problèmes", "troubleshoot", "depannage"),
    ("Fond d'écran", "personalization-background", "arriere-plan bureau image"), ("Couleurs", "colors", "theme sombre clair accent"),
    ("Thèmes", "themes", "curseur"), ("Écran de verrouillage", "lockscreen", ""), ("Barre des tâches", "taskbar", "widgets"),
    ("Polices", "fonts", "ecriture caracteres"),
    ("Applications installées", "appsfeatures", "desinstaller supprimer programme"),
    ("Applications par défaut", "defaultapps", "navigateur ouvrir avec"), ("Applications au démarrage", "startupapps", "lancement boot"),
    ("Comptes", "yourinfo", "profil utilisateur"), ("Options de connexion", "signinoptions", "mot de passe pin windows hello empreinte"),
    ("Date et heure", "dateandtime", "horloge fuseau"), ("Langue et région", "regionlanguage", "clavier francais anglais"),
    ("Saisie", "typing", "clavier correction"),
    ("Mode jeu", "gaming-gamemode", "gaming"), ("Captures", "gaming-gamedvr", "enregistrement jeu video"),
    ("Accessibilité", "easeofaccess", "loupe narrateur contraste"), ("Confidentialité et sécurité", "privacy", "autorisations"),
    ("Autorisations du micro", "privacy-microphone", "microphone"), ("Autorisations de la caméra", "privacy-webcam", "webcam"),
    ("Sécurité Windows", "windowsdefender:", "antivirus defender virus pare-feu"), ("Panneau de configuration", "control.exe", "control panel"),
    ("Gestionnaire de périphériques", "devmgmt.msc", "pilotes drivers"), ("Gestion des disques", "diskmgmt.msc", "partition"),
    ("Options d'alimentation", "powercfg.cpl", "performances"), ("Périphériques audio", "mmsys.cpl", "son enregistrement lecture"),
];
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
/// Historique de lancement de l'Explorateur : identifiant de l'appli, dernière utilisation.
unsafe fn userassist() -> HashMap<String, i64> {
    let mut v = HashMap::new();
    let mut k = HKEY::default();
    if RegOpenKeyExW(
        HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\UserAssist\\{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}\\Count"),
        None, KEY_READ, &mut k
    ).is_err() { return v; }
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
        let nom: String = String::from_utf16_lossy(&n[..ln as usize]).chars().map(|c| match c {
            'a'..='z' => ((c as u8 - b'a' + 13) % 26 + b'a') as char, 'A'..='Z' => ((c as u8 - b'A' + 13) % 26 + b'A') as char, c => c
        }).collect();
        v.insert(nom.to_lowercase(), unix_de_windows(t));
    }
    let _ = RegCloseKey(k);
    v
}
pub unsafe fn lit_recents(catalogue: &[Epingle], epingles: &[Epingle]) -> Recents {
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
        .filter_map(|e| Some((unix_de_windows(e.metadata().ok()?.last_write_time()), e.path()))).collect()).unwrap_or_default();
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
        let Some(c) = cible_raccourci(&hs(&p.to_string_lossy())) else { continue };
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
