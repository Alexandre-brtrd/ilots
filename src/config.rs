use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Epingle {
    pub nom: String, pub chemin: String, pub exe: String, pub aumid: String,
    /// Nom du groupe où l'appli est rangée ; vide si elle est seule sur la barre.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub groupe: String,
}

/// Lieu de la météo. `auto` : position donnée par Windows.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Ville { pub nom: String, pub detail: String, pub lat: f64, pub lon: f64, pub auto: bool }

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    /// Police de la barre.
    pub police: String,
    /// Hauteur des îlots, en pixels à 100 %.
    pub hauteur: f32,
    /// Opacité du verre, de 0 à 1.
    pub opacite: f32,
    /// Délai avant l'ouverture d'un menu au survol, en millisecondes.
    pub delai_menu_ms: u64,
    /// false : la barre seulement sur l'écran principal.
    pub tous_les_ecrans: bool,
    /// true : chaque barre ne montre que les fenêtres de son écran.
    pub fenetres_par_ecran: bool,
    /// true : un jeu en plein écran masque la barre sur tous les écrans.
    pub jeu_masque_tout: bool,
    /// false : les icônes gardent leurs couleurs.
    pub icones_noir_et_blanc: bool,
    /// Ce que lance un clic sur le widget de performances.
    pub gestionnaire_des_taches: String,
    /// false : laisse Windows gérer seul les applis cachées.
    pub applis_cachees: bool,
    /// true : tous les îlots groupés au centre ; false : menu et applis à gauche, widgets et système à droite.
    pub centree: bool,
    /// true : sous une fenêtre agrandie, le fond de la barre prend sa couleur.
    pub fond_assorti: bool,
    /// false : le bouton et la touche Windows ouvrent le menu Démarrer d'origine.
    pub menu_demarrer: bool,
    /// false : la loupe et Win+S ouvrent la recherche de Windows.
    pub recherche: bool,
    /// false : Alt+Tab reste celui de Windows.
    pub alt_tab: bool,
    /// Activités en direct (musique, appel, téléchargement, son...) dans les aperçus de la barre et d'Alt+Tab.
    pub activites: bool,
    /// false : pas d'île en haut de l'écran.
    pub ile: bool,
    /// Fonds d'écran animés allumés. Leurs réglages sont dans fonds.json.
    pub fond: bool,
    /// true : l'île reste affichée quand une fenêtre est agrandie. En plein écran, elle disparaît toujours.
    pub ile_agrandie: bool,
    /// Annonces de l'île que tu as coupées : son, copie, musique, notifs, batterie, reseau, majuscules, claude.
    pub ile_silences: Vec<String>,
    /// Les quatre boutons de l'île : micro, capture, eveil, sombre, verrou, bluetooth, calcul, claude.
    pub ile_boutons: Vec<String>,
    /// Durées du minuteur, en minutes.
    pub ile_minuteurs: Vec<u64>,
    /// 1 : taille normale.
    pub ile_taille: f32,
    /// true : l'île ne s'ouvre qu'au clic.
    pub ile_clic: bool,
    pub fahrenheit: bool,
    pub ville: Option<Ville>,
    /// false : pas d'historique du presse-papiers dans la barre.
    pub presse_papiers: bool,
    /// Minutes entre deux relevés automatiques des limites Claude ; 0 pour ne jamais le faire.
    pub releve_claude_min: u64,
    /// Explorateur de fichiers ouvert par Win+E. Vide : celui de Windows.
    pub explorateur: String,
    /// Interne : le nouvel explorateur a déjà été proposé dans la barre.
    pub explorateur_vu: bool,
    /// Dossier où s'ouvre Claude Code. Vide : ton dossier personnel.
    pub dossier_claude: String,
    /// Interne : le raccourci « Claude Code » a déjà été posé sur le Bureau.
    pub raccourci_claude: bool,
    /// Rempli au premier lancement à partir des épingles de Windows.
    pub epingles: Option<Vec<Epingle>>,
    /// Ménage de l'arrière-plan : programmes que tu as cochés (true) ou épargnés (false).
    pub menage: std::collections::BTreeMap<String, bool>,
    /// Interne : version de la reprise des épingles de Windows.
    pub reprise: u32,
}
impl Default for Config {
    fn default() -> Self {
        Config {
            police: "Segoe UI Variable Text".into(), hauteur: 48.0, opacite: 0.80, delai_menu_ms: 220,
            tous_les_ecrans: true, fenetres_par_ecran: false, jeu_masque_tout: true, icones_noir_et_blanc: true,
            gestionnaire_des_taches: "taskmgr.exe".into(), applis_cachees: true, centree: true, fond_assorti: true, menu_demarrer: true, recherche: true, alt_tab: true, activites: true, ile: true, ile_agrandie: false, fond: false, ile_silences: vec![], ile_boutons: ["micro", "capture", "eveil", "sombre"].map(String::from).to_vec(), ile_minuteurs: vec![1, 5, 10, 25, 50], ile_taille: 1.0, ile_clic: false, fahrenheit: false, ville: None, presse_papiers: true, explorateur: String::new(), explorateur_vu: false, releve_claude_min: 10, dossier_claude: String::new(), raccourci_claude: false, epingles: None, menage: Default::default(), reprise: 0,
        }
    }
}
pub fn dossier() -> PathBuf {
    let d = std::env::var_os("ILOTS_DOSSIER").map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Ilots"));
    let _ = std::fs::create_dir_all(d.join("ia").join("donnees"));
    d
}
/// Rend aussi un message si le fichier existe mais ne se lit pas : dans ce cas on ne l'écrase pas.
pub fn lit() -> (Config, bool) {
    let p = dossier().join("config.json");
    match lit_fichier(&p) {
        Ok(Some(s)) => match serde_json::from_str::<Config>(&s) {
            Ok(c) => (borne(c), true),
            Err(e) => {
                journal(&format!("config.json illisible : {e}"));
                // un fichier vide ou plein de zéros vient d'une coupure de courant, pas de toi : la copie prend le relais
                if s.trim_matches(|c: char| c == '\0' || c.is_whitespace()).is_empty() {
                    if let Some(c) = std::fs::read_to_string(p.with_extension("json.bak")).ok().and_then(|s| serde_json::from_str::<Config>(&s).ok()) { journal("réglages repris de la copie de secours"); let c = borne(c); ecrit(&c); return (c, true); }
                }
                (Config::default(), false)
            }
        },
        Ok(None) => { let c = Config::default(); ecrit(&c); (c, true) }
        // occupé par un antivirus ou une synchronisation : on n'écrase surtout rien
        Err(e) => { journal(&format!("config.json illisible : {e}")); (Config::default(), false) }
    }
}
/// Contenu d'un fichier de réglages ; None s'il n'existe pas. Insiste un peu s'il est occupé.
pub fn lit_fichier(p: &std::path::Path) -> std::io::Result<Option<String>> {
    let mut n = 0;
    loop {
        match std::fs::read_to_string(p) {
            Ok(s) => return Ok(Some(s.trim_start_matches('\u{feff}').to_string())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) if n >= 3 || e.kind() == std::io::ErrorKind::InvalidData => return Err(e),
            Err(_) => { n += 1; std::thread::sleep(std::time::Duration::from_millis(100)); }
        }
    }
}
/// Une valeur absurde écrite à la main ne doit pas empêcher la barre de démarrer.
fn borne(mut c: Config) -> Config {
    let b = |v: f32, a: f32, z: f32, d: f32| if v.is_finite() { v.clamp(a, z) } else { d };
    c.hauteur = b(c.hauteur, 32.0, 96.0, 48.0);
    c.opacite = b(c.opacite, 0.0, 1.0, 0.72);
    c.ile_taille = b(c.ile_taille, 0.5, 2.0, 1.0);
    for m in &mut c.ile_minuteurs { *m = (*m).clamp(1, 600); }
    c.delai_menu_ms = c.delai_menu_ms.min(5000);
    c
}
pub fn ecrit(c: &Config) {
    if let Ok(s) = serde_json::to_string_pretty(c) {
        let p = dossier().join("config.json");
        if std::fs::metadata(&p).map(|m| m.len() > 20).unwrap_or(false) { let _ = std::fs::copy(&p, p.with_extension("json.bak")); }
        ecrit_atomique(&p, s.as_bytes());
    }
}
pub fn ecrit_atomique(p: &std::path::Path, o: &[u8]) {
    let t = p.with_extension(format!("tmp{}", std::process::id()));
    // sur le disque pour de bon avant de remplacer l'ancien : une coupure de courant ne laisse pas un fichier vide
    let ok = std::fs::File::create(&t).and_then(|mut f| { use std::io::Write; f.write_all(o)?; f.sync_all() }).is_ok();
    if ok && std::fs::rename(&t, p).is_err() { let _ = std::fs::remove_file(&t); }
}
pub fn journal(m: &str) {
    use std::io::Write;
    let p = dossier().join("journal.txt");
    if std::fs::metadata(&p).map(|m| m.len() > 300_000).unwrap_or(false) { let _ = std::fs::remove_file(&p); }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        let _ = writeln!(f, "{} [{}] {}", crate::util::maintenant(), std::process::id(), m);
    }
}
