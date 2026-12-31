//! L'île : une pilule en haut de l'écran. Fine au repos, elle s'étire pour ce qui se passe et s'ouvre au survol.
mod accueil;
mod annonces;
mod minuterie;
mod pages;
pub use {accueil::BOUTONS, annonces::*, minuterie::*, pages::LIGNES};
use crate::socle::formats::*;
use crate::systeme::{animation::*, fenetres::*, image::Img, nos_fenetres::*, processus::joue_son};
use crate::releves::{meteo, Contexte};
use crate::dessin::{controles::*, gfx::*, pictos::*};
use crate::fond::biblio::Biblio;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub static METRO: Metronome = Metronome::new(WM_ILE_TIC);
/// Place autour de la pilule, pour l'ombre et le rebond.
const BORD: f32 = 22.0;
pub const LARGE: f32 = 400.0;
const HAUT_MAX: f32 = 376.0;
const DESSUS: f32 = 6.0;
/// Bas de page : les points.
const PIED: f32 = 20.0;
/// Survol avant l'ouverture, en millisecondes.
const PATIENCE: u128 = 190;

// ---- pages, de gauche à droite ----
pub const PAGES: usize = 6;
pub const ACCUEIL: usize = 0;
pub const METEO: usize = 1;
pub const POMO: usize = 2;
pub const NOTIFS: usize = 3;
pub const FOND: usize = 4;
pub const REGLAGES: usize = 5;

/// `Compact` : la pilule montre ce qui dure (musique, minuteur, micro). `Eclair` : un message bref.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Vue { Repos, Compact, Eclair, Ouvert }
/// Ce que fait un clic dans l'île.
#[derive(Clone, PartialEq, Debug)]
pub enum Geste {
    Page(usize),
    // musique
    Precedent, Pause, Suivant, Va, Appli,
    // minuteur : durée en minutes
    Lance(u64), Suspend, Ajoute, Arrete,
    /// Un des quatre boutons au choix, par sa clé.
    Bouton(&'static str),
    // météo
    Ville, Prend(usize), Position, Unite,
    // notifications
    Notif(u32), Efface(u32), Vide, Autorise,
    // fond animé
    Fond, FondAvance(bool), FondSouris, Galerie,
    // réglages
    Annonce(&'static str), Choix(&'static str), Taille, Ouverture, Agrandie,
    // Pomodoro. `PomoDuree` ne fait rien au clic : la molette y règle la durée
    PomoMarche, PomoPasse, PomoArrete, PomoDuree(usize), PomoRegle(usize, bool), PomoAuto, PomoSilence,
}
/// Ce qui doit se faire ensuite, hors de l'interface.
#[derive(Clone, PartialEq, Debug)]
pub enum Suite {
    Rien, Capture, Verrou, Claude, Lance(String),
    /// Prendre le clavier, pour taper ; puis le rendre à cette fenêtre.
    Clavier, Rend(isize),
    /// Mettre cette fenêtre devant.
    Active(isize),
}

/// La pilule : ce qu'elle montre, sa taille et sa vitesse, et la taille qu'elle vise.
pub struct Forme { pub vue: Vue, pub w: f32, pub h: f32, vw: f32, vh: f32, pub fw: f32, pub fh: f32, pub fondu: Instant, tic: Instant }
/// Page visée, position réelle pendant le glissement, et gestes en cours.
#[derive(Default)]
pub struct Pages {
    pub page: usize, pub pos: f32, vpos: f32,
    /// Glissement à la souris : départ, position de départ, et « ce n'est plus un clic ».
    pub prise: Option<(f32, f32, bool)>,
    /// Mouvement de molette accumulé, et son dernier instant.
    roule: (i32, Option<Instant>),
    /// Première notification montrée.
    pub defile: usize,
}
impl Forme {
    /// Ressort par pas de 4 ms : un léger dépassement à l'ouverture, presque aucun à la fermeture. Faux quand tout est posé.
    fn avance(&mut self, p: &mut Pages) -> bool {
        let mut dt = self.tic.elapsed().as_secs_f32().min(0.05);
        self.tic = Instant::now();
        let but = p.page as f32;
        if !anime() { self.pose(p); return self.fondu.elapsed().as_millis() <= 260; }
        let (k, c) = if self.fh * self.fw >= self.h * self.w { (340.0, 27.0) } else { (300.0, 33.0) };
        while dt > 0.0 {
            let d = dt.min(0.004);
            self.vw += ((self.fw - self.w) * k - self.vw * c) * d; self.w += self.vw * d;
            self.vh += ((self.fh - self.h) * k - self.vh * c) * d; self.h += self.vh * d;
            if p.prise.is_none() { p.vpos += ((but - p.pos) * 260.0 - p.vpos * 29.0) * d; p.pos += p.vpos * d; }
            dt -= d;
        }
        self.w = self.w.clamp(8.0, LARGE + 14.0);
        self.h = self.h.clamp(2.0, HAUT_MAX - DESSUS - 6.0);
        let taille = (self.w - self.fw).abs() < 0.25 && (self.h - self.fh).abs() < 0.25 && self.vw.abs() < 4.0 && self.vh.abs() < 4.0;
        let page = p.prise.is_none() && (p.pos - but).abs() < 0.0015 && p.vpos.abs() < 0.02;
        if !(taille && page) { return true; }
        self.pose(p);
        self.fondu.elapsed().as_millis() <= 260
    }
    /// Tout à sa place, d'un coup.
    fn pose(&mut self, p: &mut Pages) {
        (self.w, self.h, self.vw, self.vh) = (self.fw, self.fh, 0.0, 0.0);
        if p.prise.is_none() { p.pos = p.page as f32; p.vpos = 0.0; }
    }
}

pub struct Ile {
    pub hwnd: HWND, pub s: Option<Surface>, pub visible: bool,
    pub ech: f32, x: i32, y: i32,
    /// Largeur de la fenêtre, et hauteur dessinée la dernière fois.
    l: f32, haut_vu: i32,
    /// Période de la minuterie (0 : arrêtée), et nombre de battements.
    vie: u32, battement: u32,
    pub forme: Forme, pub pages: Pages,
    pub zones: Zones<Geste>,
    pub souris: (f32, f32), pub survol: Option<Instant>, pub sortie: Option<Instant>,
    /// Ouverte par un clic, même si les réglages demandent d'attendre le clic.
    pub force: bool,
    pub annonces: Annonces,
    pub minuteur: Option<Decompte>, pub pomo: Option<Pomo>, pub bilan: Bilan,
    /// Nom de ville en cours de frappe, et fenêtre à qui rendre le clavier.
    pub saisie: Option<Saisie>, pub retour: isize,
    /// Bibliothèque des fonds, relue quand elle change sur le disque ; et vignette du fond choisi.
    pub fonds: Option<(Biblio, Instant)>, fonds_date: Option<SystemTime>, fonds_vig: Option<(String, Vignette, Instant)>,
    pub micro_actif: bool, pub camera_active: bool, pub micro_coupe: Option<bool>,
    /// « Rester éveillé » : l'écran ne s'éteint pas.
    pub eveil: bool,
}
impl Ile {
    pub fn new(hwnd: HWND) -> Ile {
        let n = Instant::now();
        Ile {
            hwnd, s: None, visible: false, ech: 1.0, x: 0, y: 0, l: LARGE + 2.0 * BORD, haut_vu: 0, vie: 0, battement: 0,
            forme: Forme { vue: Vue::Repos, w: 96.0, h: 8.0, vw: 0.0, vh: 0.0, fw: 96.0, fh: 8.0, fondu: n, tic: n }, pages: Default::default(),
            zones: Default::default(), souris: (-1.0, -1.0), survol: None, sortie: None, force: false,
            annonces: Default::default(), minuteur: None, pomo: None, bilan: Default::default(), saisie: None, retour: 0,
            fonds: None, fonds_date: None, fonds_vig: None, micro_actif: false, camera_active: false, micro_coupe: None, eveil: false,
        }
    }
    /// Le minuteur et le Pomodoro survivent à un redémarrage d'Îlots.
    pub fn reprend(&mut self) { self.minuteur = reprend_minuteur(); (self.pomo, self.bilan) = reprend_pomo(); }
    pub fn pilule(&self) -> R { R::new((self.l - self.forme.w) / 2.0, DESSUS, self.forme.w, self.forme.h) }

    // ---- place et taille ----
    /// `ecran` : où se montrer, et à quelle échelle ; None : une appli occupe l'écran, l'île s'efface.
    pub unsafe fn place(&mut self, g: &mut Gfx, cx: &Contexte, ecran: Option<(RECT, f32)>) {
        let Some((rc, ech)) = ecran.filter(|_| cx.cfg.ile) else { self.cache(); return };
        let ech = ech * cx.cfg.ile_taille.clamp(0.7, 1.5);
        let pw = (self.l * ech).round() as i32;
        let (x, y) = (rc.left + (rc.right - rc.left - pw) / 2, rc.top);
        if self.visible && (x, y, ech) == (self.x, self.y, self.ech) { return; }
        (self.x, self.y, self.ech) = (x, y, ech);
        self.s = Some(Surface::new(self.hwnd, pw, ((HAUT_MAX + BORD) * ech).round() as i32));
        self.visible = true;
        // elle naît du bord de l'écran
        let f = &mut self.forme;
        (f.w, f.h, f.vw, f.vh) = (40.0, 2.0, 0.0, 0.0);
        self.montre(g, cx);
        au_dessus(self.hwnd, SWP_SHOWWINDOW);
    }
    unsafe fn cache(&mut self) {
        if !self.visible { return; }
        self.visible = false;
        self.s = None; // rend la mémoire
        self.zones.vide();
        self.forme.vue = Vue::Repos;
        (self.survol, self.saisie, self.annonces.eclair) = (None, None, None);
        self.pages = Default::default();
        METRO.arrete();
        self.bat(0);
        let _ = ShowWindow(self.hwnd, SW_HIDE);
    }
    /// Règle la minuterie de vie ; 0 l'arrête.
    unsafe fn bat(&mut self, ms: u32) {
        if self.vie == ms { return; }
        self.vie = ms;
        if ms == 0 { let _ = KillTimer(Some(self.hwnd), T_VIE); } else { SetTimer(Some(self.hwnd), T_VIE, ms, None); }
    }
    /// Choisit ce que l'île doit montrer, et la taille qui va avec.
    pub unsafe fn vise(&mut self, cx: &Contexte) {
        self.annonces.expire();
        let joue = cx.releves.musique_joue();
        let temoins = [self.micro_actif, self.camera_active, self.eveil].iter().filter(|x| **x).count() as f32;
        let pret = self.survol.is_some_and(|s| s.elapsed().as_millis() > PATIENCE) && (!cx.cfg.ile_clic || self.force);
        // une fois ouverte, elle attend que la souris soit partie pour de bon
        let occupee = self.saisie.is_some() || self.pages.prise.is_some() || self.survol.is_some()
            || self.sortie.is_some_and(|s| s.elapsed().as_millis() < 380);
        let vue = if pret || (self.forme.vue == Vue::Ouvert && occupee) { Vue::Ouvert } else if self.annonces.eclair.is_some() { Vue::Eclair }
            else if joue || self.minuteur.is_some() || self.pomo.is_some() || temoins > 0.0 { Vue::Compact } else { Vue::Repos };
        if vue != self.forme.vue {
            self.forme.vue = vue;
            self.forme.fondu = Instant::now();
            self.zones.vide();
            if vue == Vue::Ouvert { self.ouvre(cx); } else { self.force = false; }
        }
        let (w, h) = match vue {
            Vue::Repos => (96.0, 8.0),
            Vue::Compact => (self.large_compact(joue, temoins), 32.0),
            Vue::Eclair => match self.annonces.eclair.as_ref().map(|e| &e.signe) {
                Some(Signe::Son(..)) => (264.0, 40.0),
                Some(Signe::Majuscules(_)) => (196.0, 40.0),
                _ => (316.0, 54.0)
            },
            Vue::Ouvert => (LARGE, self.haut_page(cx, self.pages.page)),
        };
        let (f, p) = (&mut self.forme, &self.pages);
        let bouge = (w, h) != (f.fw, f.fh) || (f.w - w).abs() > 0.1 || (f.h - h).abs() > 0.1 || (p.prise.is_none() && (p.pos - p.page as f32).abs() > 0.001);
        if bouge {
            (f.fw, f.fh) = (w, h);
            f.tic = f.tic.max(Instant::now() - Duration::from_millis(16));
            METRO.lance(self.hwnd);
        }
        // au repos, plus rien ne tourne ; compacte sans musique, deux battements par seconde suffisent
        let calme = vue == Vue::Compact && !joue && self.survol.is_none() && self.sortie.is_none();
        self.bat(if vue == Vue::Repos && self.survol.is_none() { 0 } else if calme { 500 } else { 80 });
    }
    unsafe fn ouvre(&mut self, cx: &Contexte) {
        // on arrive d'une notification : c'est elle qu'on veut lire
        let page = match self.annonces.eclair.take().map(|e| e.signe) { Some(Signe::Notif) => NOTIFS, Some(Signe::Pomo) => POMO, _ => ACCUEIL };
        self.pages = Pages { page, pos: page as f32, prise: self.pages.prise, roule: self.pages.roule, ..Default::default() };
        let vieux = { let m = cx.releves.meteo.lock().unwrap(); m.ville.is_some() && !m.occupe && m.releve.is_none_or(|r| r.elapsed().as_secs() > 900) };
        if vieux { cx.releves.meteo(meteo::Demande::Rafraichit); }
    }
    pub unsafe fn montre(&mut self, g: &mut Gfx, cx: &Contexte) { self.vise(cx); self.dessine(g, cx); }
    pub unsafe fn montre_si_utile(&mut self, g: &mut Gfx, cx: &Contexte) { self.vise(cx); if self.forme.vue != Vue::Repos { self.dessine(g, cx); } }
    pub unsafe fn va_page(&mut self, g: &mut Gfx, cx: &Contexte, p: usize) {
        if p != self.pages.page { self.saisie = None; }
        self.pages.page = p.min(PAGES - 1);
        self.montre(g, cx);
    }

    // ---- souris ----
    /// Relit la souris. Vrai si elle est sur la pilule.
    pub unsafe fn pointe(&mut self) -> bool {
        let p = souris();
        self.souris = ((p.x - self.x) as f32 / self.ech, (p.y - self.y) as f32 / self.ech);
        let r = self.pilule();
        // jusqu'au bord de l'écran, et un peu plus large que la barrette du repos
        R::new(r.x - 6.0, -4.0, r.w + 12.0, r.bottom() + 8.0).has(self.souris.0, self.souris.1)
    }
    pub unsafe fn bouge(&mut self, g: &mut Gfx, cx: &Contexte) {
        if !self.visible { return; }
        let avant = self.zones.rang(self.souris);
        if self.pointe() {
            self.sortie = None;
            if self.survol.is_none() { self.survol = Some(Instant::now()); self.bat(80); }
        }
        if let Some((x0, p0, glisse)) = self.pages.prise {
            let dx = self.souris.0 - x0;
            if glisse || dx.abs() > 7.0 {
                self.pages.prise = Some((x0, p0, true));
                self.pages.pos = (p0 - dx / LARGE).clamp(-0.12, PAGES as f32 - 0.88);
                self.pages.vpos = 0.0;
                self.dessine(g, cx);
                return;
            }
        }
        if self.forme.vue == Vue::Ouvert && avant != self.zones.rang(self.souris) { self.dessine(g, cx); }
    }
    /// Battement tant qu'elle est survolée ou qu'elle montre quelque chose.
    pub unsafe fn vit(&mut self, g: &mut Gfx, cx: &Contexte) {
        if !self.visible { return; }
        let v = self.forme.vue;
        if self.survol.is_some() || v == Vue::Ouvert {
            if self.pointe() { self.sortie = None; self.survol.get_or_insert_with(Instant::now); }
            else { self.survol = None; self.sortie.get_or_insert_with(Instant::now); }
        }
        if v != Vue::Ouvert && self.survol.is_some_and(|s| s.elapsed().as_millis() > PATIENCE) { self.micro_coupe = cx.releves.audio.micro(); }
        self.vise(cx);
        // les ondes bougent avec la musique ; le reste ne change qu'une fois par seconde
        self.battement = self.battement.wrapping_add(1);
        let ondes = cx.releves.musique_joue() && matches!(self.forme.vue, Vue::Compact | Vue::Ouvert);
        if self.forme.vue != v || ondes || self.battement % 6 == 0 { self.dessine(g, cx); }
    }
    /// Bouton enfoncé : un clic, ou un glissement vers une autre page. Vrai s'il faut suivre la souris hors de la fenêtre.
    pub unsafe fn appui(&mut self) -> bool {
        self.pointe();
        let ouverte = self.forme.vue == Vue::Ouvert;
        if ouverte { self.pages.prise = Some((self.souris.0, self.pages.pos, false)); }
        ouverte
    }
    /// Page où mène le glissement qui se termine ; None si c'était un clic.
    pub fn glisse_vers(&mut self) -> Option<usize> {
        let (x0, _, true) = self.pages.prise.take()? else { return None };
        let (dx, n) = (self.souris.0 - x0, self.pages.page);
        Some(if dx < -45.0 { n + 1 } else if dx > 45.0 { n.saturating_sub(1) } else { n })
    }
    pub unsafe fn capture_perdue(&mut self, cx: &Contexte) { if self.pages.prise.take().is_some() { self.vise(cx); } }
    /// Molette ou pavé tactile. Un geste envoie des dizaines de petits pas : une seule page par geste.
    pub fn roule_vers(&mut self, d: i32) -> Option<usize> {
        let (mut s, quand) = self.pages.roule;
        if quand.is_none_or(|q| q.elapsed().as_millis() > 170) { s = 0; }
        // i32::MAX : la page a déjà tourné, on attend la fin du geste
        let mut page = None;
        if s != i32::MAX {
            s += d;
            if s.abs() >= 60 { page = Some(if s > 0 { (self.pages.page + 1).min(PAGES - 1) } else { self.pages.page.saturating_sub(1) }); s = i32::MAX; }
        }
        self.pages.roule = (s, Some(Instant::now()));
        page
    }

    // ---- choix de la ville ----
    pub unsafe fn tape(&mut self, g: &mut Gfx, cx: &Contexte, c: char) {
        let Some(s) = &mut self.saisie else { return };
        if !s.tape(c) { return; }
        if s.texte.trim().chars().count() >= 2 { cx.releves.meteo(meteo::Demande::Cherche(s.texte.clone())); }
        else { oublie_villes(cx); }
        self.montre(g, cx);
    }
    pub unsafe fn touche(&mut self, g: &mut Gfx, cx: &Contexte, k: VIRTUAL_KEY) -> Suite {
        if self.saisie.is_none() { return Suite::Rien; }
        match k {
            VK_ESCAPE => { self.saisie = None; oublie_villes(cx); }
            VK_RETURN => if !self.prend_ville(cx, 0) { return Suite::Rien; },
            _ => return Suite::Rien,
        }
        self.montre(g, cx);
        Suite::Rend(self.retour)
    }
    pub fn demande_ville(&mut self, cx: &Contexte) { self.saisie = Some(Saisie::neuve(40)); oublie_villes(cx); }
    pub fn prend_ville(&mut self, cx: &Contexte, i: usize) -> bool {
        let Some(v) = cx.releves.meteo.lock().unwrap().villes.get(i).cloned() else { return false };
        cx.releves.meteo(meteo::Demande::Ville(v));
        self.saisie = None;
        true
    }
    pub unsafe fn inactive(&mut self, g: &mut Gfx, cx: &Contexte) { if self.saisie.take().is_some() { self.montre(g, cx); } }

    // ---- dessin ----
    /// Une image de l'animation.
    pub unsafe fn tic(&mut self, g: &mut Gfx, cx: &Contexte) {
        METRO.recu();
        if !self.visible || !self.forme.avance(&mut self.pages) { METRO.arrete(); }
        if self.visible { self.dessine(g, cx); }
    }
    pub unsafe fn dessine(&mut self, g: &mut Gfx, cx: &Contexte) {
        let Some(mut s) = self.s.take() else { return };
        let r = self.pilule();
        let ray = (r.h / 2.0).min(30.0);
        // seules les lignes où l'île se trouve, ou se trouvait, sont redessinées et envoyées
        let ici = ((r.bottom() + 18.0) * self.ech).ceil() as i32;
        let haut = ici.max(std::mem::replace(&mut self.haut_vu, ici));
        g.debut_haut(&s, self.ech, haut);
        // presque invisible, mais Windows l'attrape : la souris poussée tout en haut de l'écran compte aussi
        g.rr(R::new(r.x, 0.0, r.w, DESSUS + 8.0), 2.0, gris(0.0, 0.012));
        if r.h > 14.0 {
            for k in 1..=5 { let k = k as f32; g.rr(R::new(r.x - k * 1.6, r.y - k * 0.6, r.w + k * 3.2, r.h + k * 2.6), ray + k * 1.6, gris(0.0, 0.055)); }
        }
        g.rr(r, ray, gris(0.0, 1.0));
        g.bord(r.inset(0.5), ray - 0.5, bl(if self.forme.vue == Vue::Repos { 0.30 } else { 0.13 }), 1.0);
        g.fondu = ((self.forme.fondu.elapsed().as_secs_f32() - 0.05) / 0.17).clamp(0.0, 1.0);
        g.rogne(r);
        // le contenu est posé à sa place finale : la pilule le découvre en s'étirant
        let f = R::new((self.l - self.forme.fw) / 2.0, DESSUS, self.forme.fw, self.forme.fh);
        // les zones sortent de l'île le temps du dessin : ses pages peuvent la lire et la modifier
        let mut zones = std::mem::take(&mut self.zones);
        zones.vide();
        let mut toile = Toile { g: &mut *g, zones: &mut zones, p: self.souris, ech: self.ech, tire: None };
        match self.forme.vue {
            Vue::Repos => {}
            Vue::Compact => self.compact(&mut toile, cx, f),
            Vue::Eclair => self.eclair(&mut toile, cx, f),
            Vue::Ouvert => self.ouverte(&mut toile, cx, f),
        }
        self.zones = zones;
        g.derogne();
        g.fondu = 1.0;
        g.fin(&mut s);
        s.montre_haut(self.x, self.y, haut);
        self.s = Some(s);
    }
    fn haut_page(&self, cx: &Contexte, p: usize) -> f32 {
        PIED + match p { ACCUEIL => accueil::haut(cx), _ => self.haut_autre(cx, p) }
    }
    unsafe fn ouverte(&mut self, toile: &mut Toile<'_, Geste>, cx: &Contexte, r: R) {
        let pos = self.pages.pos;
        for p in 0..PAGES {
            let d = p as f32 - pos;
            if d.abs() >= 0.999 { continue; }
            let q = R::new(r.x + d * LARGE, r.y, r.w, r.h);
            if p == ACCUEIL { self.accueil(toile, cx, q); } else { self.autre_page(toile, cx, q, p); }
        }
        // les points suivent le glissement
        let y = r.bottom() - 13.0;
        for p in 0..PAGES {
            let v = (1.0 - (p as f32 - pos).abs()).clamp(0.0, 1.0);
            let x = r.cx() + (p as f32 - (PAGES as f32 - 1.0) / 2.0) * 15.0;
            let w = 5.0 + 5.0 * v;
            toile.g.rr(R::new(x - w / 2.0, y - 2.5, w, 5.0), 2.5, bl(0.28 + 0.67 * v));
            toile.pose(R::new(x - 7.5, y - 9.0, 15.0, 18.0), Geste::Page(p));
        }
    }
}
fn oublie_villes(cx: &Contexte) { let mut m = cx.releves.meteo.lock().unwrap(); m.villes.clear(); m.erreur = None; }
