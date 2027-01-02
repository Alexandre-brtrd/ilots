//! Les menus au-dessus de la barre. Chacun a son contenu, avec son propre état : fermer ou changer de menu l'oublie.
pub mod activites;
mod apercu;
pub mod controle;
mod divers;
mod lanceur;
mod perf;
pub mod reglages;
pub mod repos;
mod reseau;
mod son;
pub use {apercu::*, lanceur::*, perf::*, repos::{Choix, Page as PageRepos}, reseau::*};
use crate::socle::config::Epingle;
use crate::applis::*;
use crate::releves::{self, Contexte};
use crate::dessin::{controles::*, gfx::*, miniatures::Miniatures};
use crate::barre::Zone;
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Ce que fait un clic dans un menu ou sur la barre.
#[derive(Clone, PartialEq, Debug)]
pub enum Action {
    Rien,
    /// Comme un clic sur cet élément de la barre.
    Clic(Zone),
    Fenetre(isize), Ferme(isize), Quitte(String), Ouvre(String), Lance(Epingle),
    // Démarrer et « + »
    Toutes, Choisit(usize), Energie(usize),
    // mesures et ménage
    Gestionnaire, Menage, Coche(usize), Balaie,
    // presse-papiers
    Recopie(u64), Efface(u64), EffaceTout,
    /// Menu réseau : 0 accueil, 1 Wi-Fi, 2 Bluetooth.
    Volet(u8),
    Appareil(String), Decouvre, Associe(String), Wifi(String), Valide, Oeil, Tuile(usize),
    // musique et son
    Pause, Suivant, Precedent, Position, Volume, Luminosite, Muet, VolumeDe(String), MuetDe(String),
    /// Lecture d'une appli : 0 pause, 1 précédent, 2 suivant.
    Media(String, u8),
    // page de réglages : interrupteur, curseur, fichier
    Reglage(usize), Regle(usize), Fichier,
    /// Panneau de contrôle : interrupteur, page de réglages, et arrêt en deux clics.
    Controle(usize), Reglages, Arret,
    /// Écran de veille : un de ses réglages, et leur page.
    Repos(Choix), PageRepos,
    /// La croix de la page de réglages.
    Referme,
    Terminal, Cachee(isize, u32), Mois(i32),
}
impl Action {
    /// Sans cas général : une action nouvelle doit dire si elle laisse le menu ouvert.
    pub fn ferme_le_menu(&self) -> bool {
        use Action::*;
        match self {
            Rien | Volet(_) | Appareil(_) | Decouvre | Associe(_) | Wifi(_) | Valide | Oeil | Toutes | Choisit(_) | Recopie(_) | Efface(_) | EffaceTout | Quitte(_)
            | Menage | Coche(_) | Balaie | Reglage(_) | Regle(_) | Media(..) | MuetDe(_) | VolumeDe(_) | Pause | Suivant | Precedent | Position | Volume
            | Luminosite | Muet | Mois(_) | Ferme(_) | Controle(_) | Repos(_) => false,
            // attend une confirmation, et ferme elle-même ensuite
            Energie(_) | Arret => false,
            Tuile(i) => *i > 2,
            Clic(z) => !matches!(z, Zone::Cachees | Zone::Presse | Zone::Controle | Zone::Groupe(_)),
            Fenetre(_) | Ouvre(_) | Gestionnaire | Fichier | Terminal | Lance(_) | Cachee(..) | Reglages | PageRepos | Referme => true,
        }
    }
    /// Se règle en glissant, pas en cliquant.
    pub fn se_glisse(&self) -> bool { matches!(self, Action::Volume | Action::Position | Action::Luminosite | Action::VolumeDe(_) | Action::Regle(_) | Action::Repos(Choix::Curseur(_))) }
}

/// La fenêtre des menus. Il n'y en a qu'une : passer d'un élément à l'autre change son contenu.
pub struct Menu {
    pub hwnd: HWND, pub s: Option<Surface>,
    /// Fenêtre des aperçus en direct, posée dessus.
    pub vign: HWND, pub miniatures: Miniatures,
    pub ouvert: Option<Ouvert>,
    /// Barre d'où il sort.
    pub barre: usize,
    pub ech: f32, pub x: i32, pub y: i32, pub w: f32, pub h: f32,
    pub zones: Zones<Action>,
    /// Rang de la zone visée au dernier dessin, plus un ; 0 : à redessiner.
    pub vise: usize,
    /// Ouverture du premier menu : elle reste la même quand on passe au voisin, qui n'a pas à refaire son entrée.
    pub entree: Option<Instant>,
    /// Curseur qu'on est en train de glisser.
    pub traine: Option<Action>,
    /// Minuterie d'animation en marche, et sa période.
    pub anime: bool, pub rythme: u32,
    /// Dernière recherche refermée : quand libérer les noms de fichiers.
    pub oubli: Option<Instant>,
}
impl Menu {
    pub fn neuf(hwnd: HWND, vign: HWND) -> Menu {
        Menu {
            hwnd, vign, s: None, miniatures: Default::default(), ouvert: None, barre: 0, ech: 1.0, x: 0, y: 0, w: 0.0, h: 0.0,
            zones: Default::default(), vise: 0, entree: None, traine: None, anime: false, rythme: 0, oubli: None,
        }
    }
    pub fn zone(&self) -> Option<&Zone> { self.ouvert.as_ref().map(|o| &o.zone) }
    pub fn est(&self, z: &Zone) -> bool { self.zone() == Some(z) }
    pub fn contenu(&mut self) -> Option<&mut Contenu> { self.ouvert.as_mut().map(|o| &mut o.contenu) }
    /// Reste ouvert jusqu'à un clic ailleurs, pour laisser taper.
    pub fn fige(&self) -> bool { self.ouvert.as_ref().is_some_and(|o| o.contenu.fige()) }
    pub fn vient_de_s_ouvrir(&self) -> bool { (self.est(&Zone::Reglages) || self.est(&Zone::Repos)) && self.entree.is_some_and(|t| t.elapsed().as_millis() < 700) }
    /// Point de l'écran, dans le repère du dessin.
    pub fn ici(&self, p: (i32, i32)) -> (f32, f32) { ((p.0 - self.x) as f32 / self.ech, (p.1 - self.y) as f32 / self.ech) }
    /// La bande entre la barre et le menu compte comme le menu, pour pouvoir y monter.
    pub fn dedans(&self, p: POINT) -> bool {
        self.ouvert.is_some() && p.x >= self.x && p.x < self.x + (self.w * self.ech) as i32 && p.y >= self.y
            && p.y < self.y + ((self.h + 14.0) * self.ech) as i32
    }
}
/// Élément de la barre d'où sort le menu, et ce qu'il montre.
pub struct Ouvert { pub zone: Zone, pub contenu: Contenu }

/// Ce qu'un menu retient tant qu'il est ouvert.
pub enum Contenu {
    Apercu(Apercu), Groupe(Groupe), Lanceur(Lanceur), Perf(Perf), Ia,
    /// `defile` : le titre, trop long, avance tout seul.
    Musique { defile: bool },
    Son { mixeur: Vec<(String, releves::activites::Son)> },
    Batterie,
    /// Mois montré, par rapport au mois courant.
    Heure { mois: i32 },
    Presse { defile: usize }, Cachees, Reseau(Reseau),
    /// `differe` : un réglage ne s'appliquera qu'à la fermeture.
    Reglages { differe: bool },
    Repos(Box<PageRepos>),
    /// `arme` : « Quitter » attend un second clic.
    Controle { arme: bool },
}
/// Ce qu'une touche a changé.
pub enum Frappe { Rien, Redessine, Ferme, Fait(Action) }

impl Contenu {
    /// `haut` : place libre au-dessus de la barre.
    pub fn neuf(z: &Zone, haut: f32) -> Contenu {
        match z {
            Zone::Epinglee(c) | Zone::Ouverte(c) => Contenu::Apercu(Apercu { cle: c.clone(), nb: 0, acts: vec![], cadres: vec![] }),
            Zone::Groupe(g) => Contenu::Groupe(Groupe { nom: g.clone(), acts: vec![] }),
            Zone::Demarrer => Contenu::Lanceur(Lanceur::neuf(Page::Demarrer, haut)),
            Zone::Recherche => Contenu::Lanceur(Lanceur::neuf(Page::Recherche, haut)),
            Zone::Ajouter => Contenu::Lanceur(Lanceur::neuf(Page::Ajouter, haut)),
            Zone::Perf => Contenu::Perf(Default::default()),
            Zone::Ia => Contenu::Ia,
            Zone::Musique => Contenu::Musique { defile: false },
            Zone::Presse => Contenu::Presse { defile: 0 },
            Zone::Cachees => Contenu::Cachees,
            Zone::Reseau => Contenu::Reseau(Default::default()),
            Zone::Son => Contenu::Son { mixeur: vec![] },
            Zone::Batterie => Contenu::Batterie,
            Zone::Heure => Contenu::Heure { mois: 0 },
            Zone::Reglages => Contenu::Reglages { differe: false },
            Zone::Repos => Contenu::Repos(Default::default()),
            Zone::Controle => Contenu::Controle { arme: false },
        }
    }
    /// Relevés pris une seule fois par dessin : la taille et le contenu s'accordent.
    pub fn prepare(&mut self, cx: &Contexte) {
        match self {
            Contenu::Apercu(a) => a.prepare(cx),
            Contenu::Groupe(g) => g.prepare(cx),
            Contenu::Son { mixeur } => *mixeur = releves::activites::mixeur(),
            _ => {}
        }
    }
    pub fn taille(&self, cx: &Contexte) -> (f32, f32) {
        match self {
            Contenu::Apercu(a) => a.taille(cx),
            Contenu::Groupe(g) => g.taille(cx),
            Contenu::Lanceur(l) => l.taille(),
            Contenu::Perf(p) => p.taille(cx),
            Contenu::Ia => divers::taille_ia(cx),
            Contenu::Musique { .. } => (400.0, 166.0),
            Contenu::Son { mixeur } => son::taille(mixeur.len()),
            Contenu::Batterie => (300.0, 134.0),
            Contenu::Heure { .. } => (300.0, 326.0),
            Contenu::Presse { .. } => divers::taille_presse(),
            Contenu::Cachees => divers::taille_cachees(),
            Contenu::Reseau(r) => r.taille(cx),
            Contenu::Reglages { .. } => reglages::taille(),
            Contenu::Repos(_) => repos::taille(),
            Contenu::Controle { .. } => controle::taille(),
        }
    }
    /// `entree` : ouverture du menu, d'où part le défilement d'un long titre.
    pub unsafe fn dessine(&mut self, toile: &mut Toile<'_, Action>, cx: &Contexte, r: R, entree: Option<Instant>) {
        match self {
            Contenu::Apercu(a) => a.dessine(toile, cx, r),
            Contenu::Groupe(g) => g.dessine(toile, cx, r),
            Contenu::Lanceur(l) => l.dessine(toile, cx, r),
            Contenu::Perf(p) => p.dessine(toile, cx, r),
            Contenu::Ia => divers::ia(toile, cx, r),
            Contenu::Musique { defile } => *defile = son::musique(toile, cx, r, entree),
            Contenu::Son { mixeur } => son::son(toile, cx, r, mixeur),
            Contenu::Batterie => divers::batterie(toile, cx, r),
            Contenu::Heure { mois } => divers::agenda(toile, r, *mois),
            Contenu::Presse { defile } => divers::presse(toile, cx, r, defile),
            Contenu::Cachees => divers::cachees(toile, cx, r),
            Contenu::Reseau(x) => x.dessine(toile, cx, r),
            Contenu::Reglages { differe } => reglages::dessine(toile, cx, r, *differe),
            Contenu::Repos(p) => p.dessine(toile, cx, r),
            Contenu::Controle { arme } => controle::dessine(toile, cx, r, *arme),
        }
    }
    pub fn fige(&self) -> bool { match self { Contenu::Lanceur(_) | Contenu::Reglages { .. } | Contenu::Repos(_) => true, Contenu::Reseau(r) => r.mdp.is_some(), _ => false } }
    /// Quelque chose y bouge en permanence.
    pub fn vif(&self) -> bool {
        match self {
            Contenu::Son { mixeur } => !mixeur.is_empty(),
            Contenu::Apercu(Apercu { acts, .. }) | Contenu::Groupe(Groupe { acts, .. }) => acts.iter().any(|a| activites::vif(&a.1)),
            _ => false,
        }
    }
    /// A besoin du relevé des activités en direct.
    pub fn regarde(&self) -> bool { matches!(self, Contenu::Apercu(_) | Contenu::Groupe(_) | Contenu::Son { .. }) }
    /// Fenêtres dont Windows doit montrer l'image, et leur place.
    pub fn cadres(&self) -> &[(isize, R)] { match self { Contenu::Apercu(a) => &a.cadres, _ => &[] } }
    /// Vrai si le menu a changé.
    pub fn molette(&mut self, d: i32) -> bool {
        match self {
            Contenu::Lanceur(l) => l.molette(d),
            Contenu::Reseau(r) if r.volet > 0 && r.mdp.is_none() => defile(&mut r.defile, d, 1),
            Contenu::Presse { defile: x } => defile(x, d, 1),
            Contenu::Heure { mois } => { *mois -= d.signum(); true }
            _ => false,
        }
    }
    pub unsafe fn touche(&mut self, v: VIRTUAL_KEY, cx: &Contexte) -> Frappe {
        match self {
            Contenu::Lanceur(l) => l.touche(v, cx),
            Contenu::Reseau(r) if r.mdp.is_some() && v == VK_RETURN => Frappe::Fait(Action::Valide),
            _ => Frappe::Rien,
        }
    }
    pub unsafe fn tape(&mut self, c: char, cx: &Contexte) -> Frappe {
        match self {
            Contenu::Lanceur(l) => l.tape(c, cx),
            Contenu::Reseau(r) => r.tape(c),
            Contenu::Reglages { .. } | Contenu::Repos(_) if c == '\u{1b}' => Frappe::Ferme,
            _ => Frappe::Rien,
        }
    }
}
/// Avance ou recule de `pas` lignes. Le dessin borne la fin de la liste.
fn defile(x: &mut usize, d: i32, pas: usize) -> bool { *x = if d > 0 { x.saturating_sub(pas) } else { *x + pas }; true }
/// Colonnes d'une grille de `n` cases.
fn colonnes(n: usize) -> usize { if n <= 4 { n } else if n <= 12 { 4 } else { 6 } }
