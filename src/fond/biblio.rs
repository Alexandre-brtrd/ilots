//! Bibliothèque des fonds : `fonds.json`, scènes intégrées et vignettes.
use crate::socle::{fichiers::*, formats::*};
use crate::systeme::image::Img;
use std::collections::BTreeMap;
use serde::{Deserialize, Serialize};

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
impl Default for Fond {
    fn default() -> Self {
        Fond {
            chemin: String::new(), nom: String::new(), parallaxe: true, ondes: true, halo: false, trainee: false, force: 1.0, lumiere: 1.0,
            saturation: 1.0, flou: 0.0, vitesse: 1.0, cadrage: "remplir".into(), teinte: 0, intensite: 1.0, taille: 1.0, credit: String::new(),
            erreur: String::new()
        }
    }
}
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
pub struct Ascii { pub cle: &'static str, pub nom: &'static str, pub c: [[f32; 3]; 3], pub halo: f32, pub vignette: &'static [u8], pub pret: &'static [u8] }
pub const ASCII: [Ascii; 11] = [
    Ascii {
        cle: "vagues", nom: "Vagues ASCII", c: [[0.10, 0.80, 0.80], [0.045, 0.16, 0.46], [1.0, 0.70, 0.27]], halo: 0.26,
        vignette: include_bytes!("../vignettes/vagues.jpg"), pret: include_bytes!("../ascii/vagues.cso")
    },
    Ascii {
        cle: "aurore", nom: "Aurore boréale", c: [[0.18, 0.95, 0.55], [0.12, 0.62, 0.88], [0.62, 0.24, 0.92]], halo: 0.30,
        vignette: include_bytes!("../vignettes/aurore.jpg"), pret: include_bytes!("../ascii/aurore.cso")
    },
    Ascii {
        cle: "lave", nom: "Coulée de lave", c: [[1.0, 0.74, 0.22], [1.0, 0.36, 0.06], [0.55, 0.05, 0.03]], halo: 0.34,
        vignette: include_bytes!("../vignettes/lave.jpg"), pret: include_bytes!("../ascii/lave.cso")
    },
    Ascii {
        cle: "trou", nom: "Trou noir", c: [[1.0, 0.8, 0.42], [1.0, 0.42, 0.13], [0.46, 0.16, 0.62]], halo: 0.34,
        vignette: include_bytes!("../vignettes/trou.jpg"), pret: include_bytes!("../ascii/trou.cso")
    },
    Ascii {
        cle: "neon", nom: "Néon sous la pluie", c: [[1.0, 0.16, 0.62], [0.1, 0.78, 1.0], [0.56, 0.3, 1.0]], halo: 0.36,
        vignette: include_bytes!("../vignettes/neon.jpg"), pret: include_bytes!("../ascii/neon.cso")
    },
    Ascii {
        cle: "lune", nom: "Lune et cerisier", c: [[1.0, 0.52, 0.7], [0.24, 0.27, 0.62], [1.0, 0.93, 0.78]], halo: 0.26,
        vignette: include_bytes!("../vignettes/lune.jpg"), pret: include_bytes!("../ascii/lune.cso")
    },
    Ascii {
        cle: "koi", nom: "Bassin de koïs", c: [[0.92, 0.17, 0.07], [0.95, 0.88, 0.76], [0.13, 0.42, 0.28]], halo: 0.62,
        vignette: include_bytes!("../vignettes/koi.jpg"), pret: include_bytes!("../ascii/koi.cso")
    },
    Ascii {
        cle: "meduse", nom: "Méduses", c: [[0.14, 0.33, 1.0], [0.62, 0.8, 1.0], [1.0, 0.48, 0.5]], halo: 0.72,
        vignette: include_bytes!("../vignettes/meduse.jpg"), pret: include_bytes!("../ascii/meduse.cso")
    },
    Ascii {
        cle: "phare", nom: "Phare dans la brume", c: [[0.36, 0.47, 0.62], [1.0, 0.74, 0.36], [0.74, 0.8, 0.86]], halo: 0.8,
        vignette: include_bytes!("../vignettes/phare.jpg"), pret: include_bytes!("../ascii/phare.cso")
    },
    Ascii {
        cle: "lucioles", nom: "Sous-bois aux lucioles", c: [[0.22, 0.5, 0.15], [1.0, 0.88, 0.3], [0.4, 0.3, 0.15]], halo: 0.85,
        vignette: include_bytes!("../vignettes/lucioles.jpg"), pret: include_bytes!("../ascii/lucioles.cso")
    },
    Ascii {
        cle: "dunes", nom: "Dunes au crépuscule", c: [[0.86, 0.4, 0.32], [1.0, 0.72, 0.58], [0.36, 0.07, 0.14]], halo: 0.55,
        vignette: include_bytes!("../vignettes/dunes.jpg"), pret: include_bytes!("../ascii/dunes.cso")
    },
];
pub const SCENES: [(&str, &str); 6] = [
    ("caracteres", "Caractères"), ("encre", "Encre"), ("points", "Points"), ("etoiles", "Étoiles"), ("relief", "Relief"), ("pluie", "Pluie de code")
];
pub const TEINTES: [[f32; 3]; 6] = [[0.92, 0.93, 0.95], [0.30, 0.62, 1.0], [0.25, 0.95, 0.72], [0.68, 0.45, 1.0], [1.0, 0.55, 0.25], [1.0, 0.35, 0.45]];
pub const VIDEOS: [&str; 14] = ["mp4", "m4v", "mov", "mkv", "webm", "avi", "wmv", "mpg", "mpeg", "ts", "m2ts", "3gp", "asf", "ogv"];
pub const IMAGES: [&str; 11] = ["gif", "png", "jpg", "jpeg", "bmp", "webp", "tif", "tiff", "heic", "avif", "jxl"];
impl Default for Biblio {
    fn default() -> Self {
        Biblio {
            liste: vec![], choix: "scene:vagues".into(), par_ecran: BTreeMap::new(), images_s: 60, volume: 0.0, pause_agrandie: true, batterie: 1,
            rotation_min: 0, souris: true, ascii_s: 60, version: 0
        }
    }
}
pub fn reconnu(p: &str) -> bool { let e = ext(p); VIDEOS.contains(&e.as_str()) || IMAGES.contains(&e.as_str()) || e == "hlsl" }
impl Biblio {
    pub fn lit() -> Biblio {
        let p = dossier().join("fonds.json");
        let mut b: Biblio = match lit_fichier(&p) {
            // la bibliothèque abîmée est mise de côté, pas écrasée
            Ok(Some(s)) => serde_json::from_str(&s).unwrap_or_else(|e| {
                journal(&format!("fonds.json illisible, gardé sous fonds.illisible.json : {e}"));
                let _ = std::fs::rename(&p, p.with_file_name("fonds.illisible.json"));
                Biblio::default()
            }),
            Ok(None) => Biblio::default(),
            Err(e) => { journal(&format!("fonds.json occupé : {e}")); Biblio::default() }
        };
        // 60 images par seconde par défaut depuis la 0.11
        if b.version < 1 { b.version = 1; if b.images_s == 30 { b.images_s = 60; } }
        for (i, (c, n)) in ASCII.iter().map(|a| (a.cle, a.nom)).chain(SCENES).enumerate() {
            let c = format!("scene:{c}");
            if !b.liste.iter().any(|f| f.chemin == c) {
                let i = i.min(b.liste.len());
                b.liste.insert(i, Fond { chemin: c, nom: n.to_string(), ondes: false, parallaxe: false, ..Default::default() });
            }
        }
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
        if !self.liste.iter().any(|f| f.chemin.eq_ignore_ascii_case(p)) {
            self.liste.push(Fond { chemin: p.into(), nom: c.file_stem()?.to_string_lossy().into(), ..Default::default() });
        }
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
pub fn fichier_vignette(c: &str) -> std::path::PathBuf {
    let d = dossier().join("vignettes");
    let _ = std::fs::create_dir_all(&d);
    d.join(format!("{:016x}.bgra", graine_px(c.to_lowercase().as_bytes())))
}
pub fn pose_vignette(c: &str, i: &Img) { let _ = std::fs::write(fichier_vignette(c), &i.px); }
pub fn vignette(c: &str) -> Option<Img> {
    let px = std::fs::read(fichier_vignette(c)).ok()?;
    (px.len() as u32 == VIG.0 * VIG.1 * 4).then_some(Img { w: VIG.0, h: VIG.1, px })
}
