//! L'application : l'état de l'interface, et tout ce qui relie Windows, la barre, les menus, l'île et Alt+Tab.
//!
//! Règle : dans `avec`, l'état est emprunté. Rien n'y appelle une fonction de Windows qui attend une réponse
//! (détruire une fenêtre, boîte de message, premier plan...) : ces effets se font après, une fois l'emprunt rendu.
mod aiguillage;
mod battement;
mod contextuel;
mod ecrans;
mod ile;
mod menu;
mod procedures;
mod repos;
mod survol;
pub use {battement::*, ecrans::*, procedures::classes, repos::*, survol::Survol};
use crate::socle::config::{self, Config};
use crate::systeme::{fenetres::hw, installation, nos_fenetres::ACTIVE, processus::processus};
use crate::applis::{Applis, Icones};
use crate::releves::{activites, media, perf, recherche, Contexte, Releves, VEILLE};
use crate::dessin::gfx::Gfx;
use crate::barre::Barre;
use crate::menus::{Contenu, Menu};
use crate::bascule::Alt;
use crate::ile::Ile;
use crate::repos::Veilleuse;
use std::cell::{Cell, RefCell};
use std::sync::atomic::Ordering::Relaxed;
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub struct Ui {
    pub cfg: Config,
    /// Faux : config.json existe mais ne se lit pas. On ne l'écrase jamais.
    pub cfg_ok: bool,
    pub pose: Pose,
    pub g: Gfx, pub icones: Icones,
    pub applis: Applis, pub releves: Releves,
    pub barres: Vec<Barre>, pub menu: Menu, pub ile: Ile, pub alt: Alt,
    pub survol: Survol, pub repos: Veilleuse,
    /// Une appli en plein écran masque toutes les barres.
    pub en_jeu: bool,
}
/// Ce qui est vraiment installé dans Windows, à comparer aux réglages.
#[derive(Clone, PartialEq)]
pub struct Pose { tous_les_ecrans: bool, hauteur: f32, cachees: bool, police: String }
impl Pose {
    pub fn de(c: &Config) -> Pose { Pose { tous_les_ecrans: c.tous_les_ecrans, hauteur: c.hauteur, cachees: c.applis_cachees, police: c.police.clone() } }
}
/// Ce que les procédures lisent sans emprunter `Ui`.
#[derive(Default)]
pub struct Hors {
    pub centre: Cell<isize>,
    /// Messages que Windows diffuse à tous : fenêtres, et barre recréée.
    pub m_shell: Cell<u32>, pub m_barre: Cell<u32>,
    pub gardien: Cell<isize>,
    /// Notre propre annonce de barre, à ne pas prendre pour un redémarrage d'Explorer.
    pub depart: Cell<Option<Instant>>,
    /// Place réservée dans Windows : barre, écran, hauteur.
    pub reserves: RefCell<Vec<(isize, RECT, i32)>>,
    pub fin: Cell<bool>, pub tic: Cell<u32>,
    /// Écoutes de Windows : la barre d'Explorer, et la fenêtre de devant (son fil, l'écoute, sa dernière forme).
    pub crochet: Cell<isize>, pub suivi: Cell<(u32, isize)>, pub forme: Cell<(isize, bool, bool, bool)>,
    /// Des nouvelles de fenêtres attendent d'être traitées ensemble.
    pub groupe: Cell<bool>,
    pub verrou: Cell<bool>, pub eteint: Cell<bool>, pub absent: Cell<bool>,
}
thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
    static HORS: Hors = Hors::default();
}
/// Accès à l'état. None si on est déjà dedans (message imbriqué) : le prochain battement rattrapera.
pub fn avec<T>(f: impl FnOnce(&mut Ui) -> T) -> Option<T> { UI.with(|u| u.try_borrow_mut().ok().and_then(|mut u| u.as_mut().map(f))) }
pub fn hors<T>(f: impl FnOnce(&Hors) -> T) -> T { HORS.with(f) }
pub fn centre() -> HWND { hw(hors(|h| h.centre.get())) }
pub fn installe(u: Ui) { UI.with(|x| *x.borrow_mut() = Some(u)); }

impl Ui {
    pub fn neuve(cfg: Config, cfg_ok: bool, g: Gfx, icones: Icones, releves: Releves, menu: Menu, ile: Ile, alt: Alt) -> Ui {
        Ui {
            pose: Pose::de(&cfg), cfg, cfg_ok, g, icones, applis: Default::default(), releves, barres: vec![], menu, ile, alt,
            survol: Default::default(), repos: Default::default(), en_jeu: false
        }
    }
    pub fn cx(&self) -> Contexte<'_> { Contexte { cfg: &self.cfg, applis: &self.applis, icones: &self.icones, releves: &self.releves } }
    /// L'île, de quoi dessiner, et ce qu'elle lit.
    pub fn vue_ile(&mut self) -> (&mut Ile, &mut Gfx, Contexte<'_>) {
        let Ui { cfg, g, icones, applis, releves, ile, .. } = self;
        (ile, g, Contexte { cfg, applis, icones, releves })
    }
    pub fn vue_alt(&mut self) -> (&mut Alt, &mut Gfx, Contexte<'_>) {
        let Ui { cfg, g, icones, applis, releves, alt, .. } = self;
        (alt, g, Contexte { cfg, applis, icones, releves })
    }
    /// Toute nouvelle fenêtre doit être ici, sinon l'appli active s'oublie quand elle passe devant.
    fn est_a_nous(&self, h: HWND) -> bool {
        h == self.menu.hwnd || h == self.menu.vign || h == self.ile.hwnd || self.alt.contient(h) || self.repos.contient(h) || self.barres.iter().any(|b| b.hwnd == h)
    }

    // ---- réglages ----
    /// Passé le démarrage, seul endroit qui écrit config.json.
    fn garde(&self) { if self.cfg_ok { config::ecrit(&self.cfg); } }
    /// Seul chemin pour changer un réglage : page, menu du clic droit, île, épingles.
    /// Ce qui touche à l'installation (écrans, zone cachée) attend `accorde`.
    pub unsafe fn change(&mut self, f: impl FnOnce(&mut Config)) {
        let demarrage = self.cfg.demarrage;
        f(&mut self.cfg);
        if self.cfg.demarrage != demarrage { installation::bascule_demarrage(); self.cfg.demarrage = installation::au_demarrage(); }
        self.garde();
        self.maj_applis();
        self.verifie_jeu();
        self.redessine_tout();
        self.redessine_menu();
    }
    /// Interrupteur basculé à la main : `change`, puis ce que son état entraîne tout de suite.
    pub unsafe fn bascule(&mut self, f: impl FnOnce(&mut Config)) {
        let (ile, fond) = (self.cfg.ile, self.cfg.fond);
        self.change(f);
        if self.cfg.fond != fond {
            if self.cfg.fond { self.releves.lien.lance(ACTIVE, &[]); } else { self.releves.lien.arrete(); }
            self.ile.fonds = None;
        }
        // sans l'île, plus rien ne permettrait de les arrêter
        if ile && !self.cfg.ile { self.ile_eteinte(); }
    }

    // ---- applis ----
    pub unsafe fn maj_applis(&mut self) {
        let f = GetForegroundWindow();
        let a_nous = self.est_a_nous(f);
        self.applis.maj(self.cfg.epingles.as_deref().unwrap_or_default(), f.0 as isize, a_nous);
    }
    /// `frais` : une appli vient de s'arrêter, le relevé d'arrière-plan serait en retard.
    pub unsafe fn maj_tourne(&mut self, frais: bool) {
        if self.applis.actif != 0 {
            let e = self.applis.de(self.applis.actif).and_then(|a| a.epingle.clone().or_else(|| crate::applis::epingle_de(a)));
            if let Some(e) = e { recherche::note(&e); }
        }
        let p = perf::noms();
        if frais || p.is_empty() { self.applis.maj_tourne(&processus()); } else { self.applis.maj_tourne(&p); }
    }
    /// Après une fermeture : l'aperçu suit tout de suite, et le menu se ferme s'il n'a plus rien à montrer.
    pub unsafe fn retire_fenetre(&mut self, h: isize) {
        self.applis.fermees.insert(h, Instant::now());
        self.maj_applis();
        self.dessine_barres();
        self.suit_fenetres();
    }

    // ---- relevés ----
    /// Les fils savent ce qu'on regarde. À appeler après toute ouverture et toute fermeture, d'un menu ou d'Alt+Tab.
    fn accorde_releves(&self) {
        let c = self.menu.ouvert.as_ref().map(|o| &o.contenu);
        VEILLE.details.store(matches!(c, Some(Contenu::Perf(_))), Relaxed);
        let regarde = self.cfg.activites && (self.alt.ouvert() || c.is_some_and(|c| c.regarde()));
        activites::regarde(regarde);
        if regarde { self.releves.ordonne(media::Ordre::Regarde); }
    }
    pub unsafe fn volume(&mut self, v: f32) {
        self.releves.volume(v);
        self.dessine_barres();
        if matches!(self.menu.ouvert.as_ref().map(|o| &o.contenu), Some(Contenu::Son { .. } | Contenu::Reseau(_))) { self.dessine_menu(true); }
    }
}
