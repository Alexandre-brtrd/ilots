//! Recherche : applis, réglages de Windows, fichiers et dossiers personnels.
//! Les noms sont relevés à l'ouverture et oubliés peu après la fermeture ; aucun contenu n'est lu.
use crate::config::Epingle;
use crate::util::sans_accent;
use std::os::windows::fs::MetadataExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Genre { Appli, Reglage, Fichier, Dossier }
pub fn section(g: Genre) -> u8 { match g { Genre::Appli => 0, Genre::Reglage => 1, _ => 2 } }
#[derive(Clone, Debug)]
pub struct Trouvaille { pub genre: Genre, pub ep: Epingle, pub detail: String }

struct Entree { parent: u32, nom: Box<str>, norme: Box<str>, date: u64, dossier: bool }
#[derive(Default)]
pub struct Index { dossiers: Vec<String>, l: Vec<Entree>, pub fini: bool, /// Dernière recherche : texte, taille de l'index à ce moment, et noms retenus.
    avant: (String, usize, Vec<u32>) }
pub type Partage = Arc<Mutex<Index>>;
/// Numéro du relevé en cours : en lancer un autre, ou fermer, arrête le précédent.
static TOUR: AtomicU32 = AtomicU32::new(0);
const MAX: usize = 300_000;

/// Dossiers de programmation ou de service : des dizaines de milliers de fichiers que personne ne cherche.
fn ignore(n: &str) -> bool {
    n.starts_with('.') || n.starts_with('$') || matches!(n, "appdata" | "node_modules" | "target" | "__pycache__" | "venv" | "env" | "site-packages" | "anaconda3" | "miniconda3" | "application data" | "local settings" | "intelgraphicsprofiles")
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
    let mut a: Vec<(u8, usize, Trouvaille)> = applis.iter().filter_map(|e| Some((rang(&sans_accent(&e.nom), &f)?, e.nom.len(), Trouvaille { genre: Genre::Appli, ep: e.clone(), detail: "Appli".into() }))).collect();
    a.sort_by_key(|x| (x.0, x.1));
    let mut r: Vec<(u8, usize, Trouvaille)> = REGLAGES.iter().filter_map(|(n, c, m)| {
        let nom = sans_accent(n);
        // un mot-clé ne vaut que par son début : « son » ne doit pas trouver « personnalisation »
        let q = rang(&nom, &f).filter(|q| *q < 3).or_else(|| (f.len() > 1 && m.split(' ').any(|k| k.starts_with(&f))).then_some(2))?;
        Some((q, nom.len(), Trouvaille { genre: Genre::Reglage, ep: Epingle { nom: n.to_string(), chemin: if c.contains('.') || c.contains(':') { c.to_string() } else { format!("ms-settings:{c}") }, ..Default::default() }, detail: "Paramètres Windows".into() }))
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
        let v: Vec<_> = if suite { i.avant.2.iter().map(|n| *n as usize).chain(i.avant.1..total).filter_map(essai).collect() } else { (0..total).filter_map(essai).collect() };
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
        let court = p.strip_prefix(&maison).map(|x| x.trim_start_matches('\\').replace('\\', " › ")).filter(|x| !x.is_empty()).unwrap_or("Dossier personnel".into());
        (q, 0, Trouvaille { genre: if e.dossier { Genre::Dossier } else { Genre::Fichier }, ep: Epingle { nom: e.nom.to_string(), chemin: format!("{}\\{}", p.trim_end_matches('\\'), e.nom), ..Default::default() }, detail: court })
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
    ("Wi-Fi", "network-wifi", "wifi reseau internet"), ("Réseau et Internet", "network", "connexion ethernet"), ("VPN", "network-vpn", ""), ("Mode avion", "network-airplanemode", ""), ("Point d'accès mobile", "network-mobilehotspot", "partage hotspot"),
    ("Bluetooth et appareils", "bluetooth", "ecouteurs casque manette"), ("Souris", "mousetouchpad", "curseur vitesse"), ("Pavé tactile", "devices-touchpad", "touchpad"), ("Imprimantes et scanners", "printers", "impression"), ("Caméras", "camera", "webcam"),
    ("Affichage", "display", "ecran resolution luminosite echelle moniteur hdr"), ("Graphiques", "display-advancedgraphics", "gpu carte"), ("Éclairage nocturne", "nightlight", "lumiere bleue"), ("Son", "sound", "audio volume micro haut-parleur sortie"), ("Mélangeur de volume", "apps-volume", "audio mixeur"),
    ("Notifications", "notifications", "alertes"), ("Ne pas déranger", "quiethours", "concentration"), ("Alimentation et batterie", "powersleep", "veille energie autonomie"), ("Stockage", "storagesense", "disque espace nettoyage"), ("Multitâche", "multitasking", "fenetres snap bureaux"), ("Presse-papiers", "clipboard", "copier coller historique"),
    ("Informations système", "about", "pc version specifications nom processeur"), ("Mise à jour Windows", "windowsupdate", "update"), ("Récupération", "recovery", "reinitialiser restaurer"), ("Activation", "activation", "licence cle"), ("Résolution des problèmes", "troubleshoot", "depannage"),
    ("Fond d'écran", "personalization-background", "arriere-plan bureau image"), ("Couleurs", "colors", "theme sombre clair accent"), ("Thèmes", "themes", "curseur"), ("Écran de verrouillage", "lockscreen", ""), ("Barre des tâches", "taskbar", "widgets"), ("Polices", "fonts", "ecriture caracteres"),
    ("Applications installées", "appsfeatures", "desinstaller supprimer programme"), ("Applications par défaut", "defaultapps", "navigateur ouvrir avec"), ("Applications au démarrage", "startupapps", "lancement boot"),
    ("Comptes", "yourinfo", "profil utilisateur"), ("Options de connexion", "signinoptions", "mot de passe pin windows hello empreinte"), ("Date et heure", "dateandtime", "horloge fuseau"), ("Langue et région", "regionlanguage", "clavier francais anglais"), ("Saisie", "typing", "clavier correction"),
    ("Mode jeu", "gaming-gamemode", "gaming"), ("Captures", "gaming-gamedvr", "enregistrement jeu video"), ("Accessibilité", "easeofaccess", "loupe narrateur contraste"), ("Confidentialité et sécurité", "privacy", "autorisations"), ("Autorisations du micro", "privacy-microphone", "microphone"), ("Autorisations de la caméra", "privacy-webcam", "webcam"),
    ("Sécurité Windows", "windowsdefender:", "antivirus defender virus pare-feu"), ("Panneau de configuration", "control.exe", "control panel"), ("Gestionnaire de périphériques", "devmgmt.msc", "pilotes drivers"), ("Gestion des disques", "diskmgmt.msc", "partition"), ("Options d'alimentation", "powercfg.cpl", "performances"), ("Périphériques audio", "mmsys.cpl", "son enregistrement lecture"),
];
