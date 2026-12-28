//! Les barres (une par écran) et le menu déroulant commun.
use crate::applis::*;
use crate::config::{self, Config, Epingle};
use crate::gfx::*;
use crate::media::Ordre;
use crate::perf::Reseau;
use crate::util::*;
use crate::{audio, cherche, ia, media, menage, perf, presse, rapides, recents, sansfil, zone};
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Instant;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WM_REVEIL: u32 = WM_APP + 1;
/// Le catalogue ou les noms de fichiers ont avancé.
pub const WM_TROUVE: u32 = WM_APP + 15;
pub const WM_BARRE_APPLI: u32 = WM_APP + 2;
pub const T_SURVOL: usize = 1;
pub const T_LENT: usize = 2;
pub const T_ANIME: usize = 3;
/// Marge transparente au-dessus des îlots, pour l'ombre.
const OMBRE: f32 = 8.0;
pub const MARGE: f32 = 8.0;
/// Lignes visibles dans la liste des applis à ajouter.
const LIGNES: usize = 9;
/// Hauteur du champ de recherche sur l'écran.
const HAUT: f32 = 0.17;
/// Applis montrées dans le ménage.
const MENAGE: usize = 12;
/// Lignes visibles dans l'historique du presse-papiers.
const COPIES: usize = 7;

/// `watts` : positif en charge, négatif sur batterie. `temps` : secondes avant 100 % ou avant la panne.
#[derive(Clone, Copy, Default, Debug)]
pub struct Batterie { pub pct: u8, pub secteur: bool, pub charge: bool, pub watts: Option<f32>, pub temps: Option<i64> }
#[derive(Clone, PartialEq, Debug)]
pub enum Zone { Demarrer, Recherche, Ajouter, Epinglee(String), Ouverte(String), Groupe(String), Perf, Ia, Musique, Presse, Cachees, Reseau, Son, Batterie, Heure, Reglages }
#[derive(Clone, PartialEq, Debug)]
pub enum Action {
    Rien, Clic(Zone), Fenetre(isize), Ferme(isize), Ouvre(String), Gestionnaire, Menage, Coche(usize), Balaie, Quitte(String), Toutes, Recopie(u64), Efface(u64), EffaceTout,
    /// Menu réseau : 0 accueil, 1 Wi-Fi, 2 Bluetooth
    Volet(u8), Appareil(String), Decouvre, Associe(String), Wifi(String), Valide, Oeil,
    Pause, Suivant, Precedent, Position, Volume, Luminosite, Muet, /// Lecture d'une appli : 0 pause, 1 précédent, 2 suivant.
    Media(String, u8), VolumeDe(String), MuetDe(String), /// Page de réglages : interrupteur, curseur, fichier.
    Reglage(usize), Regle(usize), Fichier, Tuile(usize), Terminal, Choisit(usize), Lance(Epingle), Energie(usize), Cachee(isize, u32), Mois(i32),
}
/// Icône en cours de déplacement. `cle` : appli, ou « g:nom » pour un groupe entier.
#[derive(Clone, Debug)]
pub struct Prise { pub barre: usize, pub cle: String, pub x0: i32, pub actif: bool }
#[derive(Clone, PartialEq, Debug)]
enum Cible { Insere(usize), Groupe(String) }
pub struct Barre {
    pub hwnd: HWND, pub ecran: isize, pub rc: RECT, pub ech: f32, pub s: Option<Surface>, pub x: i32, pub y: i32,
    pub zones: Vec<(R, Zone)>, pub visible: bool, pub fond: Option<(u8, u8, u8)>, pub bande: crate::bande::Bande, empreinte: u64,
}
pub struct Menu { pub hwnd: HWND, pub vign: HWND, s: Option<Surface>, pub zone: Option<Zone>, barre: usize, ech: f32, x: i32, y: i32, w: f32, h: f32, ouvert: Option<Instant>, zones: Vec<(R, Action)>, vignettes: Vec<isize>, vdef: Vec<(isize, R)>, vus: Vec<isize>, vpos: (i32, i32, i32), vif: bool, /// Activités relevées une fois par dessin : la taille et le contenu s'accordent.
    acts: Vec<(Appli, crate::activites::Act)>, mixeur: Vec<(String, crate::activites::Son)>, nb: usize, empreinte: u64 }

pub struct Ui {
    /// Alt+Tab, et fenêtres de la plus récemment utilisée à la plus ancienne
    pub ile: crate::ile::Ile, pub alt: crate::bascule::Alt, pub mru: Vec<isize>,
    pub cfg: Config, pub cfg_ok: bool, pub g: Gfx, pub barres: Vec<Barre>, pub menu: Menu,
    pub suivi: Suivi, pub ic: Icones, pub ep: Vec<Appli>, pub ouv: Vec<Appli>, pub actif: isize, pub clignote: HashSet<isize>, pub fermees: HashMap<isize, Instant>,
    /// Épingles dont le programme tourne, même sans fenêtre.
    pub tourne: HashSet<String>, chemins: HashMap<u32, String>,
    pub perf: perf::Partage, pub reg: Arc<perf::Reglages>, pub ia: ia::Partage, pub media: media::Partage, pub ordres: Sender<Ordre>, pub rap: rapides::Partage, pub rapo: Sender<rapides::Ordre>, pub audio: audio::Audio, pub son: Option<(f32, bool)>,
    /// None sur un PC fixe
    pub batterie: Option<Batterie>,
    /// Recherche d'une appli à ajouter
    pub catalogue: Arc<std::sync::Mutex<Vec<Epingle>>>, pub filtre: String, pub index: cherche::Partage, pub trouvailles: Vec<cherche::Trouvaille>, oubli: Option<Instant>, pub recents: Arc<std::sync::Mutex<recents::Recents>>, toutes: bool, defile: usize, choix: usize, arme: Option<usize>,
    survol: Option<(usize, Zone, Instant)>, sortie: Option<Instant>, menage: Option<Vec<menage::Ligne>>, bilan: Option<String>, defile_titre: bool, vu_souris: Instant, rythme: u32, gele: Option<(u32, Instant)>, souris: (i32, i32), mois: i32, traine: Option<Action>,
    /// Élément sur lequel on vient de cliquer : son menu ne se rouvre pas tant que la souris n'en est pas sortie.
    pub tait: Option<(usize, Zone)>, pub prise: Option<Prise>, pub en_jeu: bool, anime: bool, pub lien: crate::fond::Lien,
    pub sf: sansfil::Partage, pub sfo: Option<sansfil::Ordres>, pub volet: u8, pub mdp: Option<(sansfil::Reseau, String)>, pub mdp_vu: bool, suivi_souris: bool, tic_son: u32, /// Barre parcourue au clavier : rang de l'élément choisi.
    pub clavier: Option<usize>,
}

/// « Éditeur » se trouve en tapant « editeur ».
pub fn graine(s: &str) -> u64 { let mut h = std::collections::hash_map::DefaultHasher::new(); s.hash(&mut h); h.finish() }

impl Ui {
    #[allow(clippy::too_many_arguments)]
    pub fn new(cfg: Config, cfg_ok: bool, g: Gfx, menu: HWND, vign: HWND, alt: crate::bascule::Alt, ile: crate::ile::Ile, ic: Icones, perf: (perf::Partage, Arc<perf::Reglages>), ia: ia::Partage, media: (media::Partage, Sender<Ordre>), rap: (rapides::Partage, Sender<rapides::Ordre>)) -> Ui {
        Ui {
            lien: Default::default(), sf: Default::default(), sfo: None, volet: 0, mdp: None, mdp_vu: false,
            ile, alt, mru: vec![], cfg, cfg_ok, g, barres: vec![],
            menu: Menu { hwnd: menu, vign, s: None, zone: None, barre: 0, ech: 1.0, x: 0, y: 0, w: 0.0, h: 0.0, ouvert: None, zones: vec![], vignettes: vec![], vdef: vec![], vus: vec![], vpos: (0, 0, 0), vif: false, acts: vec![], mixeur: vec![], nb: 0, empreinte: 0 },
            suivi: Suivi::default(), ic, ep: vec![], ouv: vec![], actif: 0, clignote: HashSet::new(), fermees: HashMap::new(), tourne: HashSet::new(), chemins: HashMap::new(), perf: perf.0, reg: perf.1, ia, media: media.0, ordres: media.1, rap: rap.0, rapo: rap.1,
            audio: Default::default(), son: None, batterie: None, catalogue: Default::default(), filtre: String::new(), index: Default::default(), trouvailles: vec![], oubli: None, recents: Default::default(), toutes: false, defile: 0, choix: 0, arme: None, vu_souris: Instant::now(), rythme: 0, survol: None, sortie: None, menage: None, bilan: None, defile_titre: false, gele: None, souris: (i32::MIN, 0), mois: 0, traine: None, tait: None, prise: None, en_jeu: false, anime: false, suivi_souris: false, tic_son: 0, clavier: None,
        }
    }

    // ---- écrans ----
    pub unsafe fn ecrans(&self) -> Vec<(isize, RECT, f32, bool)> {
        unsafe extern "system" fn f(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL { (*(l.0 as *mut Vec<HMONITOR>)).push(m); TRUE }
        let mut v: Vec<HMONITOR> = vec![];
        let _ = EnumDisplayMonitors(None, None, Some(f), LPARAM(&mut v as *mut _ as isize));
        let mut o: Vec<_> = v.into_iter().map(|m| {
            let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(m, &mut i);
            let (mut dx, mut dy) = (96, 96);
            let _ = windows::Win32::UI::HiDpi::GetDpiForMonitor(m, windows::Win32::UI::HiDpi::MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            (m.0 as isize, i.rcMonitor, dx as f32 / 96.0, i.dwFlags & 1 != 0)
        }).collect();
        o.sort_by_key(|e| (!e.3, e.1.left, e.1.top));
        if !self.cfg.tous_les_ecrans { o.truncate(1); }
        o
    }
    /// Fenêtres à créer/détruire pour coller aux écrans branchés. Rend celles à détruire.
    pub unsafe fn ajuste_ecrans(&mut self, cree: unsafe fn() -> HWND) -> Vec<HWND> {
        let e = self.ecrans();
        if e.is_empty() { return vec![]; } // écran en veille : on garde tout tel quel
        while self.barres.len() < e.len() {
            let h = cree();
            self.barres.push(Barre { hwnd: h, ecran: 0, rc: RECT::default(), ech: 0.0, s: None, x: 0, y: 0, zones: vec![], visible: false, fond: None, bande: Default::default(), empreinte: 0 });
        }
        let trop: Vec<_> = self.barres.drain(e.len()..).map(|b| b.hwnd).collect();
        // la barre qui suivait la souris a pu partir avec son écran
        if !trop.is_empty() { self.suivi_souris = false; self.survol = None; self.prise = None; }
        for (b, (m, rc, ech, _)) in self.barres.iter_mut().zip(e) {
            b.ecran = m;
            if b.rc == rc && b.ech == ech && b.s.is_some() { continue; }
            b.rc = rc; b.ech = ech; b.empreinte = 0;
            let h = ((self.cfg.hauteur + OMBRE + MARGE) * ech).round() as i32;
            b.x = rc.left; b.y = rc.bottom - h;
            b.s = Some(Surface::new(b.hwnd, rc.right - rc.left, h));
        }
        trop
    }
    /// (fenêtre, rectangle de l'écran, hauteur à réserver) pour chaque barre.
    pub fn reserves(&self) -> Vec<(HWND, RECT, i32)> {
        self.barres.iter().map(|b| (b.hwnd, b.rc, ((self.cfg.hauteur + MARGE * 1.5) * b.ech).round() as i32)).collect()
    }

    // ---- état ----
    pub unsafe fn maj_fenetres(&mut self) {
        let ep = self.cfg.epingles.clone().unwrap_or_default();
        let (e, o) = self.suivi.applis(&ep, &self.ouv);
        self.ep = e; self.ouv = o;
        if !self.fermees.is_empty() {
            self.fermees.retain(|h, t| t.elapsed().as_millis() < 2500 && IsWindow(Some(hw(*h))).as_bool());
            let f = &self.fermees;
            for a in self.ep.iter_mut().chain(&mut self.ouv) { a.fens.retain(|x| !f.contains_key(&x.h)); }
            self.ouv.retain(|a| !a.fens.is_empty());
        }
        let a = GetForegroundWindow().0 as isize;
        if self.ep.iter().chain(&self.ouv).any(|x| x.fens.iter().any(|f| f.h == a)) { self.actif = a; }
        else if a != 0 && !self.est_a_nous(hw(a)) { self.actif = 0; }
        self.clignote.remove(&a);
    }
    /// `frais` : une appli vient de s'arrêter, le relevé d'arrière-plan serait en retard.
    pub unsafe fn maj_tourne(&mut self, frais: bool) {
        if self.actif != 0 { if let Some(a) = self.ep.iter().chain(&self.ouv).find(|a| a.fens.iter().any(|f| f.h == self.actif)) { if let Some(e) = a.epingle.clone().or_else(|| epingle_de(a)) { recents::note(&e); } } }
        let procs = if frais { std::sync::Arc::new(perf::processus()) } else { let p = perf::noms(); if p.is_empty() { std::sync::Arc::new(perf::processus()) } else { p } };
        // le chemin d'un programme ne change pas : on ne le lit qu'une fois
        let vus: HashSet<u32> = procs.iter().map(|p| p.0).collect();
        self.chemins.retain(|k, _| vus.contains(k));
        for p in procs.iter() { self.chemins.entry(p.0).or_insert_with(|| crate::windows_bar::nom_exe(p.0).filter(|c| c.to_lowercase().contains("\\windowsapps\\")).unwrap_or_default()); }
        let store: Vec<String> = self.chemins.values().filter(|c| !c.is_empty()).cloned().collect();
        let l: HashSet<String> = procs.iter().map(|p| p.1.to_lowercase()).collect();
        // explorer.exe tourne toujours : pour lui, seule une fenêtre compte
        self.tourne = self.ep.iter().filter(|a| a.epingle.as_ref().map(|e| {
            let n = e.exe.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
            (!n.is_empty() && n != "explorer.exe" && l.contains(&n)) || paquet_tourne(e, &store)
        }).unwrap_or(false)).map(|a| a.cle.clone()).collect();
    }
    /// Après une fermeture : l'aperçu suit tout de suite, et le menu se ferme s'il n'a plus rien à montrer.
    pub unsafe fn retire_fenetre(&mut self, h: isize) {
        self.fermees.insert(h, Instant::now());
        self.maj_fenetres();
        self.dessine_barres();
        self.suit_fenetres();
    }
    pub unsafe fn suit_fenetres(&mut self) {
        let Some(Zone::Epinglee(c) | Zone::Ouverte(c)) = self.menu.zone.clone() else { return };
        if !self.appli(&c).map(|a| !a.fens.is_empty() || (self.menu.nb == 0 && self.vivante(a))).unwrap_or(false) { self.ferme_menu(); } else { self.dessine_menu(true); }
    }
    fn est_a_nous(&self, h: HWND) -> bool { h == self.menu.hwnd || h == self.menu.vign || h == self.ile.hwnd || self.alt.contient(h) || self.barres.iter().any(|b| b.hwnd == h) }
    /// Masque tout pendant un jeu. Rend vrai si l'état a changé.
    pub unsafe fn verifie_jeu(&mut self) -> bool {
        let l = toutes();
        let pe: Vec<bool> = self.barres.iter().map(|b| plein_ecran(b.ecran, b.rc, &l)).collect();
        // l'écran du jeu reste masqué ; les autres suivent si le jeu est au premier plan
        let fg = GetForegroundWindow();
        let em = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST).0 as isize;
        let premier = self.cfg.jeu_masque_tout && self.barres.iter().zip(&pe).any(|(b, p)| *p && b.ecran == em);
        let mut change = false;
        for (i, p) in pe.iter().enumerate() {
            let vis = !*p && !premier;
            if self.barres[i].visible != vis {
                change = true;
                self.barres[i].visible = vis;
                self.barres[i].empreinte = 0;
                // elle apparaît et disparaît en fondu ; une fois transparente, elle est vraiment cachée
                if vis { let _ = ShowWindow(self.barres[i].hwnd, SW_SHOWNOACTIVATE); }
            }
        }
        for i in 0..self.barres.len() { if self.barres[i].visible { self.maj_fond(i, &l); } }
        self.lance_bande();
        let jeu = !self.barres.is_empty() && self.barres.iter().all(|b| !b.visible);
        if jeu != self.en_jeu { self.en_jeu = jeu; self.reg.pause.store(jeu, Relaxed); }
        // l'île s'efface dès qu'une appli occupe tout son écran
        let libre = !jeu && self.barres.first().map(|b| b.visible && !pe[0] && (self.cfg.ile_agrandie || agrandie(b.ecran, &l).is_none())).unwrap_or(false);
        self.ile_place(libre);
        if change { self.ferme_menu(); }
        change
    }
    unsafe fn maj_fond(&mut self, i: usize, l: &[HWND]) {
        let ag = agrandie(self.barres[i].ecran, l).filter(|_| self.cfg.fond_assorti);
        if let Some(a) = ag {
            let h = self.barres[i].hwnd;
            let q = &mut self.barres[i].bande;
            if !q.prete(a.0 as isize) { self.relance_teinte(h, 180); return; }
            if q.age() < 400 { self.relance_teinte(h, 260); }
            // teinte stable : lire l'écran coûte, on y revient toutes les trois secondes ou dès que la fenêtre active change
            else if self.barres[i].fond.is_some() && !self.barres[i].bande.perimee(self.actif) { return; }
        } else { self.barres[i].bande.lache(); }
        let b = &self.barres[i];
        let (rc, res) = (b.rc, ((self.cfg.hauteur + MARGE * 1.5) * b.ech).round() as i32);
        let f = if let Some(a) = ag {
            let mut r = RECT::default();
            let _ = GetWindowRect(a, &mut r);
            // quelques pixels au-dessus de la place réservée : la dernière ligne visible de la fenêtre
            let y = (rc.bottom - res - (3.0 * b.ech).ceil() as i32).min(r.bottom - (12.0 * b.ech) as i32);
            couleur_bande(rc.left, y, rc.right - rc.left).or(b.fond)
        } else { None };
        self.barres[i].bande.note(self.actif);
        let b = &self.barres[i];
        // un menu ouvert cache une partie de la fenêtre : on garde la teinte d'avant
        if self.menu.zone.is_some() && f.is_some() && b.fond.is_some() { return; }
        self.barres[i].fond = f;
    }
    pub unsafe fn au_dessus(&self) {
        if self.ile.visible { let _ = SetWindowPos(self.ile.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
        for b in self.barres.iter().filter(|b| b.visible) { let _ = SetWindowPos(b.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
    }

    // ---- dessin de la barre ----
    fn fens_de<'a>(&self, a: &'a Appli, ecran: isize) -> Vec<&'a Fen> { a.fens.iter().filter(|f| !self.cfg.fenetres_par_ecran || f.ecran == ecran).collect() }

    pub unsafe fn dessine_barres(&mut self) {
        for i in 0..self.barres.len() { if self.barres[i].visible { self.dessine_barre(i); } }
    }
    pub unsafe fn redessine_tout(&mut self) { for b in &mut self.barres { b.empreinte = 0; } self.dessine_barres(); }
    unsafe fn dessine_barre(&mut self, n: usize) {
        let Some(mut s) = self.barres[n].s.take() else { return };
        let (ech, ecran) = (self.barres[n].ech, self.barres[n].ecran);
        let larg = s.w as f32 / ech;
        let (y, h) = (OMBRE, self.cfg.hauteur);
        let k = h / 48.0;
        let m = self.perf.lock().unwrap().clone();
        let ias = self.ia.lock().unwrap().clone();
        let mus = self.media.lock().unwrap().clone();
        let t = heure();
        let sur = self.survol.as_ref().filter(|x| x.0 == n).map(|x| x.1.clone()).or_else(|| if self.menu.barre == n { self.menu.zone.clone() } else { None });
        let ouv: Vec<Appli> = self.ouv.iter().filter(|a| !self.fens_de(a, ecran).is_empty()).cloned().collect();
        let ep = self.cases();
        let hh = format!("{:02}:{:02}", t.wHour, t.wMinute);
        let dd = format!("{}. {} {}", &JOURS[t.wDayOfWeek as usize][..3], t.wDay, abrege(t.wMonth));
        let px = (24.0 * k * ech).round() as i32;
        let ics: HashMap<String, Option<Paire>> = self.ep.iter().chain(&ouv).map(|a| (a.cle.clone(), self.ic.prend(a, px))).collect();

        // on ne redessine que si quelque chose de visible a changé
        let e = graine(&format!("{:.0}|{:.0}|{:?}|{:?}|{:?}|{:?}|{}|{}|{:?}|{:?}|{:?}|{}|{}|{:?}|{:?}|{:?}", m.cpu, m.ram, m.gpu.map(|x| x as i32), (m.reseau, m.signal), ias, mus.as_ref().map(|m| (&m.titre, m.joue)), hh, dd, sur, self.son, self.actif,
            self.g.generation, self.clignote.len(), ep.iter().chain(&ouv).map(|a| (&a.cle, self.fens_de(a, ecran).len())).collect::<Vec<_>>(), ics.values().filter(|x| x.is_some()).count(), (self.batterie.map(|b| (b.pct, b.secteur)), self.ep.iter().map(|a| (self.tourne.contains(&a.cle), a.fens.len(), a.epingle.as_ref().map(|e| e.groupe.clone()))).collect::<Vec<_>>(), self.prise.as_ref().filter(|p| p.actif && p.barre == n).map(|p| (p.cle.clone(), self.souris)))));
        if e == self.barres[n].empreinte { self.barres[n].s = Some(s); return; }
        self.barres[n].empreinte = e;

        let mut z: Vec<(R, Zone)> = vec![];
        self.g.debut(&s, ech);
        let ray = (h * 0.34).min(18.0);
        let op = self.cfg.opacite;
        let pas = 42.0 * k;
        let verre = |g: &mut Gfx, r: R| { g.verre(r, ray, op) };
        let sel = |x: &Zone| sur.as_ref() == Some(x);

        // droite : musique, applis cachées, réseau, son, heure
        let lh = self.g.largeur(&dd, 11.0 * k, 500).max(self.g.largeur(&hh, 13.0 * k, 600)) + 22.0 * k;
        let mut el: Vec<(Zone, f32)> = vec![];
        if mus.is_some() { el.push((Zone::Musique, 40.0 * k)); }
        if self.cfg.presse_papiers { el.push((Zone::Presse, 36.0 * k)); }
        if self.cfg.applis_cachees { el.push((Zone::Cachees, 34.0 * k)); }
        el.push((Zone::Reseau, 38.0 * k)); el.push((Zone::Son, 38.0 * k));
        if self.batterie.is_some() { el.push((Zone::Batterie, 66.0 * k)); }
        el.push((Zone::Heure, lh));
        let ld: f32 = el.iter().map(|x| x.1).sum::<f32>() + 8.0 * k;
        let lg = 2.0 * pas + 8.0 * k;
        let sobre = larg < 1250.0;
        let lp = if sobre { 140.0 } else { 212.0 } * k;
        let li = if sobre { 84.0 } else { 150.0 } * k;
        // de gauche à droite : Démarrer et recherche, applis épinglées et « + », applis ouvertes, widgets, système
        let plus = 30.0 * k;
        let (ne, no) = (ep.len() as f32, ouv.len() as f32);
        let eo = if no > 0.0 { 8.0 + 8.0 * k } else { 0.0 };
        let fixe = lg + lp + li + ld + 32.0 + 8.0 * k + plus + eo;
        let pg = ((larg - 2.0 * MARGE - fixe) / (ne + no).max(1.0)).clamp(26.0 * k, pas);
        // trop d'applis pour l'écran : les dernières ouvertes sont laissées de côté
        let nb_max = (((larg - 2.0 * MARGE - fixe) / pg + 0.02).max(0.0)) as usize;
        let nbe = ep.len().min(nb_max);
        let nbo = ouv.len().min(nb_max - nbe);
        let we = nbe as f32 * pg + plus + 8.0 * k;
        let wo = if nbo > 0 { nbo as f32 * pg + 8.0 * k } else { 0.0 };
        let total = lg + 8.0 + we + if nbo > 0 { 8.0 + wo } else { 0.0 } + 8.0 + lp + 8.0 + li + 8.0 + ld;
        let groupe = self.cfg.centree;
        let xg = if groupe { ((larg - total) / 2.0).max(MARGE) } else { MARGE };
        let xe = xg + lg + 8.0;
        let xo = xe + we + 8.0;
        let xd = if groupe { xg + total - ld } else { larg - MARGE - ld };
        let xp = xd - 8.0 - li - 8.0 - lp;

        // gauche : Démarrer et recherche
        let r = R::new(xg, y, lg, h);
        verre(&mut self.g, r);
        for (i, zo) in [Zone::Demarrer, Zone::Recherche].into_iter().enumerate() {
            let c = R::new(r.x + 4.0 * k + i as f32 * pas, y, pas, h);
            self.fond(c, sel(&zo), k);
            if i == 0 { logo(&self.g, c.cx(), c.cy(), 17.0 * k, sel(&zo)); } else { loupe(&self.g, c.cx(), c.cy(), 15.0 * k, sel(&zo)); }
            z.push((c, zo));
        }

        // droite
        let r = R::new(xd, y, ld, h);
        verre(&mut self.g, r);
        let mut x = r.x + 4.0 * k;
        for (zo, l) in el {
            let c = R::new(x, y, l, h);
            let a = sel(&zo);
            self.fond(c, a, k);
            let co = bl(if a { 1.0 } else { 0.88 });
            match zo {
                Zone::Musique => note(&self.g, c.cx(), c.cy(), 15.0 * k, co, mus.as_ref().map(|m| m.joue).unwrap_or(false)),
                Zone::Cachees => { let (cx, cy, d) = (c.cx(), c.cy(), 4.5 * k); self.g.poly(&[(cx - d, cy + d * 0.5), (cx, cy - d * 0.5), (cx + d, cy + d * 0.5)], false, co, 1.6 * k); }
                Zone::Presse => presse_papiers(&self.g, c.cx(), c.cy(), 16.0 * k, co),
                Zone::Reseau => reseau(&self.g, c.cx(), c.cy(), 17.0 * k, co, m.reseau, m.signal),
                Zone::Son => haut_parleur(&self.g, c.cx(), c.cy(), 16.0 * k, co, self.son),
                Zone::Batterie => {
                    let Batterie { pct: p, secteur: ch, .. } = self.batterie.unwrap_or_default();
                    batterie(&self.g, c.x + 17.0 * k, c.cy(), 18.0 * k, co, p, ch);
                    self.g.txt(&p.to_string(), R::new(c.x + 32.0 * k, c.y, 28.0 * k, c.h), 12.5 * k, 600, Al::G, co);
                }
                _ => {
                    self.g.txt(&hh, R::new(c.x, y + 7.0 * k, c.w, 18.0 * k), 13.0 * k, 600, Al::C, bl(0.96));
                    self.g.txt(&dd, R::new(c.x, y + 24.0 * k, c.w, 16.0 * k), 11.0 * k, 500, Al::C, bl(0.62));
                }
            }
            z.push((c, zo));
            x += l;
        }

        // milieu : les deux widgets
        let rp = R::new(xp, y, lp, h);
        verre(&mut self.g, rp);
        self.fond_widget(rp, sel(&Zone::Perf), ray);
        let cols: Vec<(&str, Option<f32>)> = if sobre { vec![("CPU", Some(m.cpu)), ("RAM", Some(m.ram))] } else { vec![("CPU", Some(m.cpu)), ("RAM", Some(m.ram)), ("GPU", m.gpu)] };
        let cl = (lp - 16.0 * k) / cols.len() as f32;
        for (i, (nom, val)) in cols.iter().enumerate() {
            let c = R::new(rp.x + 8.0 * k + i as f32 * cl, y, cl, h).inset(0.0);
            self.g.txt(nom, R::new(c.x + 6.0 * k, y + 8.0 * k, cl, 14.0 * k), 10.0 * k, 600, Al::G, bl(0.52));
            self.g.txt(&val.map(|v| format!("{v:.0}")).unwrap_or("–".into()), R::new(c.x, y + 7.0 * k, cl - 7.0 * k, 15.0 * k), 13.0 * k, 600, Al::D, bl(0.96));
            jauge(&self.g, R::new(c.x + 6.0 * k, y + 31.0 * k, cl - 13.0 * k, 4.0 * k), val.unwrap_or(0.0));
        }
        z.push((rp, Zone::Perf));
        let ri = R::new(rp.right() + 8.0, y, li, h);
        verre(&mut self.g, ri);
        self.fond_widget(ri, sel(&Zone::Ia), ray);
        // deux cercles : les deux premières limites de la première IA (Claude : 5 heures et 7 jours)
        let f = ias.iter().find(|u| u.pire().is_some()).or(ias.first()).map(|u| u.fenetres.clone()).unwrap_or_default();
        for i in 0..2 {
            let v = f.get(i).and_then(|f| f.pct);
            let nom = f.get(i).map(|f| abrege_limite(&f.nom)).unwrap_or(["5 h", "7 j"][i].into());
            let cl = (li - 12.0 * k) / 2.0;
            let x = ri.x + 6.0 * k + i as f32 * cl;
            let cx = if sobre { x + cl / 2.0 } else { x + 21.0 * k };
            anneau(&self.g, cx, ri.cy(), 14.5 * k, 3.0 * k, v);
            self.g.txt(&v.map(|v| format!("{v:.0}")).unwrap_or("–".into()), R::new(cx - 16.0 * k, y, 32.0 * k, h), 11.0 * k, 700, Al::C, bl(0.97));
            if !sobre { self.g.txt(&nom, R::new(cx + 20.0 * k, y, cl - 38.0 * k, h), 11.0 * k, 600, Al::G, bl(0.6)); }
        }
        z.push((ri, Zone::Ia));

        // applis épinglées, puis celles ouvertes en plus
        for (cote, l) in [(0, &ep), (1, &ouv)] {
            let (nb, p) = (if cote == 0 { nbe } else { nbo }, pg);
            if cote == 1 && nb == 0 { continue; }
            let r = R::new(if cote == 0 { xe } else { xo }, y, if cote == 0 { we } else { wo }, h);
            verre(&mut self.g, r);
            if cote == 0 {
                let c = R::new(r.right() - 4.0 * k - plus, y, plus, h);
                let s = sel(&Zone::Ajouter);
                self.fond(c, s, k);
                let (cx, cy, d, co) = (c.cx(), c.cy(), 4.8 * k, bl(if s { 1.0 } else { 0.5 }));
                self.g.trait_((cx - d, cy), (cx + d, cy), co, 1.5 * k);
                self.g.trait_((cx, cy - d), (cx, cy + d), co, 1.5 * k);
                z.push((c, Zone::Ajouter));
            }
            for (i, a) in l.iter().take(nb).enumerate() {
                let c = R::new(r.x + 4.0 * k + i as f32 * p, y, p, h);
                let grp = a.cle.strip_prefix("g:").filter(|_| cote == 0).map(|g| g.to_string());
                let zo = if let Some(g) = &grp { Zone::Groupe(g.clone()) } else if cote == 0 { Zone::Epinglee(a.cle.clone()) } else { Zone::Ouverte(a.cle.clone()) };
                let fs = self.fens_de(a, ecran);
                let act = fs.iter().any(|f| f.h == self.actif);
                let appel = fs.iter().any(|f| self.clignote.contains(&f.h));
                if act { self.g.rr(R::new(c.x + 1.0, y + 5.0 * k, c.w - 2.0, h - 10.0 * k), 10.0 * k, bl(0.12)); }
                self.fond(c, sel(&zo), k);
                let t = px as f32 / ech;
                let ir = R::new(((c.cx() - t / 2.0) * ech).round() / ech, ((y + h / 2.0 - t / 2.0 - 1.5 * k) * ech).round() / ech, t, t);
                // en couleur dès que l'appli tourne : franche avec une fenêtre, un peu adoucie en arrière-plan
                let fond = fs.is_empty() && self.tourne.contains(&a.cle);
                let al = if sel(&zo) || !fs.is_empty() { 1.0 } else if fond { 0.80 } else { 0.55 };
                // l'icône qu'on déplace laisse une trace pâle à sa place
                let ici = self.prise.as_ref().map(|p| p.actif && p.cle == a.cle).unwrap_or(false);
                if let Some(g) = &grp { let m = self.membres(g); let gr = R::new(ir.cx() - 17.0 * k, ir.cy() - 17.0 * k, 34.0 * k, 34.0 * k); self.dessine_groupe(&m, &ics, gr, if ici { 0.2 } else { 1.0 }); }
                else { self.icone(ics.get(&a.cle).cloned().flatten(), &a.cle, &a.nom, ir, sel(&zo) || !fs.is_empty() || fond, if ici { 0.2 } else { al }); }
                // trait : fenêtre active, ou qui réclame ton attention
                if act || appel { self.g.rr(R::new(c.cx() - 7.0 * k, y + h - 6.5 * k, 14.0 * k, 2.6 * k), 1.3 * k, bl(if appel { 1.0 } else { 0.9 })); }
                if appel { self.g.rond(ir.right(), ir.y + 1.0, 3.6 * k, bl(1.0)); }
                z.push((c, zo));
            }
        }
        if let Some(pr) = self.prise.clone().filter(|p| p.actif && p.barre == n) {
            self.barres[n].zones = z.clone();
            let cel: Vec<(R, String)> = z.iter().filter_map(|(r, z)| match z { Zone::Epinglee(c) => Some((*r, c.clone())), Zone::Groupe(g) => Some((*r, format!("g:{g}"))), _ => None }).collect();
            match self.cible() {
                Some(Cible::Groupe(t)) => if let Some((r, _)) = cel.iter().find(|c| c.1 == t) { self.g.bord(R::new(r.x + 2.0, r.y + 5.0 * k, r.w - 4.0, r.h - 10.0 * k), 11.0 * k, bl(0.9), 1.6); },
                Some(Cible::Insere(i)) => {
                    let x = if i < cel.len() { cel[i].0.x } else { cel.last().map(|c| c.0.right()).unwrap_or(xe + 4.0 * k) };
                    self.g.rr(R::new(x - 1.2, y + 9.0 * k, 2.4, h - 18.0 * k), 1.2, bl(0.95));
                }
                None => {}
            }
            let t = 26.0 * k;
            let cx = (self.souris.0 - self.barres[n].x) as f32 / ech;
            let r = R::new(cx - t / 2.0, y + h / 2.0 - t / 2.0 - 1.0, t, t);
            if let Some(g) = pr.cle.strip_prefix("g:") { let m = self.membres(g); self.dessine_groupe(&m, &ics, R::new(cx - 17.0 * k, y + h / 2.0 - 17.0 * k, 34.0 * k, 34.0 * k), 1.0); }
            else { let nom = self.appli(&pr.cle).map(|a| a.nom.clone()).unwrap_or_default(); self.icone(ics.get(&pr.cle).cloned().flatten(), &pr.cle, &nom, r, true, 1.0); }
        }
        self.g.fin(&mut s);
        let b = &mut self.barres[n];
        b.bande.memorise(&mut s);
        b.zones = z;
        b.s = Some(s);
        self.pose_barre(n);
    }
    unsafe fn fond(&self, c: R, sel: bool, k: f32) { if sel { self.g.rr(R::new(c.x + 1.0, c.y + 5.0 * k, c.w - 2.0, c.h - 10.0 * k), 10.0 * k, bl(0.10)); } }
    unsafe fn fond_widget(&self, r: R, sel: bool, ray: f32) { if sel { self.g.rr(r.inset(1.0), ray - 1.0, bl(0.055)); } }
    unsafe fn icone(&mut self, i: Option<Paire>, cle: &str, nom: &str, r: R, sel: bool, a: f32) {
        match i {
            Some(p) => {
                let k = graine(&format!("{cle}{}", p.0.w)) & !1;
                let nb = self.cfg.icones_noir_et_blanc && !sel;
                self.g.image(if nb { k } else { k | 1 }, if nb { &p.1 } else { &p.0 }, r, a);
            }
            None => {
                self.g.rr(r, r.w * 0.28, bl(0.14));
                self.g.txt(&nom.chars().next().unwrap_or('?').to_uppercase().to_string(), r, r.h * 0.55, 600, Al::C, bl(0.9 * a));
            }
        }
    }

    // ---- souris ----
    fn zone_en(&self, x: i32, y: i32) -> Option<(usize, Zone)> {
        for (i, b) in self.barres.iter().enumerate().filter(|b| b.1.visible) {
            if b.ech <= 0.0 { continue; }
            // le bord de l'écran compte aussi : viser le coin en bas à gauche ouvre Démarrer
            let (px, py) = ((x - b.x) as f32 / b.ech, ((y - b.y) as f32 / b.ech).min(OMBRE + self.cfg.hauteur - 1.0));
            if y < b.y || y >= b.rc.bottom || x < b.rc.left || x >= b.rc.right { continue; }
            if let Some(z) = b.zones.iter().find(|z| z.0.has(px, py)) { return Some((i, z.1.clone())); }
        }
        None
    }
    pub unsafe fn zone_souris(&self) -> Option<(usize, Zone)> { let mut p = POINT::default(); let _ = GetCursorPos(&mut p); self.zone_en(p.x, p.y) }
    fn dans_menu(&self, x: i32, y: i32) -> bool {
        let m = &self.menu;
        // la bande entre la barre et le menu compte comme le menu, pour pouvoir y monter
        m.zone.is_some() && x >= m.x && x < m.x + (m.w * m.ech) as i32 && y >= m.y && y < m.y + ((m.h + 14.0) * m.ech) as i32
    }
    pub unsafe fn souris_bouge(&mut self, h: HWND) {
        if !self.suivi_souris { self.suivi_souris = true; SetTimer(Some(h), T_SURVOL, 16, None); }
    }
    /// Mouvement signalé par Windows : la surbrillance suit sans attendre le prochain battement.
    pub unsafe fn suit_souris(&mut self, h: HWND) {
        // une souris de jeu envoie jusqu'à 1000 positions par seconde : une sur sept suffit
        if self.vu_souris.elapsed().as_millis() < 7 { return; }
        self.vu_souris = Instant::now();
        self.tic_survol(h);
    }
    /// Appelé à chaque image tant que la souris est sur la barre ou qu'un menu est ouvert.
    pub unsafe fn tic_survol(&mut self, h: HWND) {
        let mut p = POINT::default();
        if GetCursorPos(&mut p).is_err() { return; }
        let bouge = (p.x, p.y) != self.souris;
        self.souris = (p.x, p.y);
        let avant = (self.survol.as_ref().map(|s| (s.0, s.1.clone())), self.menu.zone.clone(), self.menu.barre);
        if let Some(a) = self.traine.clone() {
            if GetAsyncKeyState(clic_gauche()) >= 0 { self.fin_glisse(a); } else { self.glisse(&a); return; }
        }
        if let Some(pr) = &mut self.prise {
            if GetAsyncKeyState(clic_gauche()) >= 0 && !pr.actif { self.prise = None; }
            else {
                if !pr.actif && (p.x - pr.x0).abs() as f32 > 7.0 * self.barres[pr.barre.min(self.barres.len() - 1)].ech { pr.actif = true; self.ferme_menu(); }
                if self.prise.as_ref().map(|p| p.actif).unwrap_or(false) { self.survol = None; self.dessine_barres(); return; }
            }
        }
        let z = self.zone_en(p.x, p.y);
        let dm = self.dans_menu(p.x, p.y);
        match (&z, &self.survol) {
            (Some((n, zo)), Some((n0, z0, _))) if n == n0 && zo == z0 => {}
            (Some((n, zo)), _) => self.survol = Some((*n, zo.clone(), Instant::now())),
            (None, _) => self.survol = None,
        }
        if self.tait.is_some() && self.tait != self.survol.as_ref().map(|s| (s.0, s.1.clone())) { self.tait = None; }
        if let Some((n, zo, t)) = self.survol.clone() {
            let menu = !matches!(zo, Zone::Demarrer | Zone::Recherche | Zone::Ajouter) && self.tait.is_none() && !self.fige();
            let courant = self.menu.zone.as_ref() == Some(&zo) && self.menu.barre == n;
            // menu déjà ouvert à côté : on passe de l'un à l'autre plus vite
            let d = if self.menu.zone.is_some() { self.cfg.delai_menu_ms.min(90) } else { self.cfg.delai_menu_ms };
            if menu && !courant && t.elapsed().as_millis() as u64 >= d && t.elapsed().as_millis() < 100_000 { self.ouvre_menu(n, zo.clone()); }
            if courant || menu || self.fige() { self.sortie = None; } else if self.menu.zone.is_some() && self.sortie.is_none() { self.sortie = Some(Instant::now()); }
        } else if dm || self.menu_appli_ouvert() { self.sortie = None; }
        else if self.menu.zone.is_some() && !self.fige() {
            let s = *self.sortie.get_or_insert_with(Instant::now);
            if s.elapsed().as_millis() > 260 { self.ferme_menu(); }
        }
        // la barre ne change que si l'élément survolé ou le menu change ; le reste passe par `rafraichit`
        if avant != (self.survol.as_ref().map(|s| (s.0, s.1.clone())), self.menu.zone.clone(), self.menu.barre) { self.dessine_barres(); }
        if self.menu.zone.is_some() && bouge { self.dessine_menu(false); }
        if self.survol.is_none() && self.menu.zone.is_none() {
            self.suivi_souris = false;
            self.souris.0 = i32::MIN;
            let _ = KillTimer(Some(h), T_SURVOL);
            self.dessine_barres();
        }
    }

    /// Win+T puis flèches : 0 entrée, 1 précédent, 2 suivant, 3 valider, 4 sortir. Rend l'élément à activer.
    pub unsafe fn au_clavier(&mut self, k: usize) -> Option<Zone> {
        let n = self.barres.iter().position(|b| b.visible)?;
        let nb = self.barres[n].zones.len();
        if nb == 0 || k == 4 || (k > 0 && self.clavier.is_none()) { self.clavier = None; self.survol = None; self.ferme_menu(); self.dessine_barres(); return None; }
        let i = match (k, self.clavier) { (0, None) => self.barres[n].zones.iter().position(|z| matches!(z.1, Zone::Epinglee(_) | Zone::Groupe(_) | Zone::Ouverte(_))).unwrap_or(0), (1, Some(i)) => (i + nb - 1) % nb, (3, Some(i)) => i.min(nb - 1), (_, i) => (i.unwrap_or(0) + 1) % nb };
        let z = self.barres[n].zones[i].1.clone();
        if k == 3 { self.clavier = None; self.survol = None; self.ferme_menu(); self.dessine_barres(); return Some(z); }
        self.clavier = Some(i);
        self.survol = Some((n, z.clone(), Instant::now()));
        if matches!(z, Zone::Demarrer | Zone::Recherche | Zone::Ajouter) { self.ferme_menu(); } else { self.ouvre_menu(n, z); }
        self.dessine_barres();
        None
    }
    // ---- menu ----
    /// Les menus d'ajout et Démarrer restent ouverts jusqu'à un clic ailleurs, pour laisser taper une recherche.
    pub fn fige(&self) -> bool { self.mdp.is_some() || matches!(self.menu.zone, Some(Zone::Ajouter | Zone::Demarrer | Zone::Recherche | Zone::Reglages)) }
    /// Ouvre ou ferme un menu à recherche. Sans souris dessus (touche Windows), sur l'écran du curseur.
    pub unsafe fn bascule_recherche(&mut self, z: Zone) {
        if self.menu.zone.as_ref() == Some(&z) { self.ferme_menu(); return; }
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let vis: Vec<usize> = (0..self.barres.len()).filter(|i| self.barres[*i].visible).collect();
        let Some(n) = vis.iter().copied().find(|&i| { let r = self.barres[i].rc; p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom }).or(vis.first().copied()) else { return };
        self.choix = 0; self.arme = None;
        self.filtre.clear(); self.defile = 0;
        let (c, h) = (self.catalogue.clone(), self.menu.hwnd.0 as isize);
        self.trouvailles.clear();
        if z == Zone::Recherche {
            self.oubli = None;
            cherche::releve(&self.index, move || unsafe { let _ = PostMessageW(Some(hw(h)), WM_TROUVE, WPARAM(0), LPARAM(0)); });
        }
        self.toutes = false;
        let (rec, ep) = (self.recents.clone(), (z == Zone::Demarrer).then(|| self.cfg.epingles.clone().unwrap_or_default()));
        // relu à chaque ouverture : une appli installée entre-temps apparaît
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let l = catalogue();
            if let Some(e) = ep { let r = recents::lit(&l, &e); *rec.lock().unwrap() = r; }
            *c.lock().unwrap() = l;
            let _ = PostMessageW(Some(hw(h)), WM_TROUVE, WPARAM(0), LPARAM(0));
        });
        self.souris_bouge(self.barres[n].hwnd);
        self.ouvre_menu(n, z);
    }
    /// Applis du catalogue qui correspondent à la recherche, avec leur rang.
    fn trouve(&self) -> Vec<(usize, Epingle)> {
        let f = sans_accent(&self.filtre);
        let mut v: Vec<_> = self.catalogue.lock().unwrap().iter().cloned().enumerate().filter(|e| f.split_whitespace().all(|m| sans_accent(&e.1.nom).contains(m))).collect();
        if !f.is_empty() { v.sort_by_key(|e| !sans_accent(&e.1.nom).starts_with(&f)); }
        v
    }
    /// Lignes qui tiennent sous le champ, sans toucher la barre.
    fn place(&self) -> usize {
        let b = &self.barres[self.menu.barre.min(self.barres.len() - 1)];
        let h = (b.y - b.rc.top) as f32 / b.ech;
        (((h * (1.0 - HAUT) - 72.0 - 3.0 * 26.0 - 40.0) / 42.0).max(3.0)) as usize
    }
    pub unsafe fn cherche(&mut self) {
        if self.menu.zone != Some(Zone::Recherche) { if self.menu.zone.is_some() { self.rafraichit(); } return; }
        // la sélection suit son résultat si la liste s'enrichit pendant qu'on choisit
        let avant = if self.choix > 0 { self.trouvailles.get(self.choix).map(|t| t.ep.clone()) } else { None };
        let c = self.catalogue.lock().unwrap().clone();
        self.trouvailles = cherche::trouve(&self.filtre, &c, &self.index, self.place());
        self.choix = avant.and_then(|e| self.trouvailles.iter().position(|t| t.ep == e)).unwrap_or(0);
        self.dessine_menu(true);
    }
    unsafe fn m_recherche(&mut self, r: R, p: (f32, f32)) {
        use cherche::Genre::*;
        let c = R::new(r.x + 8.0, r.y + 8.0, r.w - 16.0, 48.0);
        loupe(&self.g, c.x + 24.0, c.cy(), 18.0, false);
        let vide = self.filtre.is_empty();
        let t = if vide { "Applis, fichiers, paramètres".to_string() } else { self.filtre.clone() };
        let lt = self.g.largeur(&t, 18.0, 500);
        let place = c.w - 66.0;
        // un texte trop long glisse vers la gauche : on voit toujours ce qu'on tape
        self.g.txt_defile(&t, R::new(c.x + 48.0, c.y, place, c.h), 18.0, 500, bl(if vide { 0.40 } else { 0.98 }), (lt - place + 4.0).max(0.0), lt.max(place) + 400.0);
        self.g.rr(R::new(c.x + 48.0 + if vide { -3.0 } else { lt.min(place - 4.0) + 2.0 }, c.cy() - 11.0, 1.6, 22.0), 0.8, bl(0.85));
        if vide { return; }
        self.g.trait_((r.x + 18.0, r.y + 62.0), (r.right() - 18.0, r.y + 62.0), bl(0.09), 1.0);
        let l = self.trouvailles.clone();
        let mut y = r.y + 68.0;
        if l.is_empty() {
            let t = if self.index.lock().unwrap().fini { "Aucun résultat" } else { "Recherche…" };
            self.g.txt(t, R::new(r.x, y, r.w, 42.0), 13.0, 500, Al::C, bl(0.55));
            return;
        }
        let px = (26.0 * self.menu.ech).round() as i32;
        let groupe = |g: cherche::Genre| match g { Appli => "Applis", Reglage => "Paramètres", _ => "Fichiers et dossiers" };
        let mut avant = "";
        for (i, t) in l.iter().enumerate() {
            let g = groupe(t.genre);
            if g != avant { avant = g; self.g.txt(g, R::new(r.x + 22.0, y + 3.0, 300.0, 20.0), 11.0, 600, Al::G, bl(0.5)); y += 26.0; }
            let c = R::new(r.x + 8.0, y, r.w - 16.0, 42.0);
            let s = c.has(p.0, p.1);
            let ch = i == self.choix;
            if ch || s { self.g.rr(c.inset(1.0), 11.0, bl(if ch { 0.15 } else { 0.07 })); }
            // une icône par type de fichier suffit ; programmes et raccourcis ont chacun la leur
            let ext = t.ep.nom.rsplit_once('.').map(|x| x.1.to_lowercase()).unwrap_or_default();
            let cle = match t.genre { Dossier => "type:dossier".into(), Reglage => "type:reglage".into(), Fichier if !matches!(ext.as_str(), "exe" | "lnk" | "ico" | "url" | "appref-ms") => format!("type:{ext}"), Fichier => t.ep.chemin.to_lowercase(), Appli => cle_epingle(&t.ep) };
            let source = if t.genre == Reglage { Epingle { aumid: "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel".into(), ..Default::default() } } else { t.ep.clone() };
            let a = crate::applis::Appli { cle: cle.clone(), nom: t.ep.nom.clone(), epingle: Some(source), fens: vec![] };
            let ic = self.ic.prend(&a, px);
            self.icone(ic, &cle, &t.ep.nom, R::new(c.x + 12.0, c.y + 8.0, 26.0, 26.0), ch || s, if ch || s { 1.0 } else { 0.85 });
            let fichier = matches!(t.genre, Fichier | Dossier);
            let ln = if fichier { c.w * 0.54 } else { c.w - 170.0 };
            self.g.txt(&t.ep.nom, R::new(c.x + 50.0, c.y, ln - 50.0, c.h), 13.5, 500, Al::G, bl(if ch || s { 1.0 } else { 0.86 }));
            if fichier { self.g.txt(&t.detail, R::new(c.x + ln + 10.0, c.y, c.w - ln - 24.0, c.h), 11.5, 500, Al::D, bl(0.48)); }
            self.menu.zones.push((c, Action::Lance(t.ep.clone())));
            y += 42.0;
        }
    }
    /// Libère les noms de fichiers deux minutes après la dernière recherche.
    pub fn allege(&mut self) {
        if self.menu.zone == Some(Zone::Recherche) { return; }
        if self.oubli.map(|t| t.elapsed().as_secs() > 120).unwrap_or(false) { self.oubli = None; cherche::oublie(&self.index); }
    }
    pub unsafe fn tape(&mut self, c: char) {
        if let Some((_, m)) = &mut self.mdp {
            match c { '\u{8}' => { m.pop(); } '\u{1b}' => self.mdp = None, c if !c.is_control() && m.chars().count() < 63 => m.push(c), _ => return }
            self.dessine_menu(true); return;
        }
        if !self.fige() { return; }
        self.choix = 0;
        match c { '\u{8}' => { self.filtre.pop(); } '\u{1b}' => { self.ferme_menu(); return; } '\r' => return, c if !c.is_control() && self.filtre.chars().count() < 60 => self.filtre.push(c), _ => {} }
        self.defile = 0;
        if self.menu.zone == Some(Zone::Recherche) { self.cherche(); } else { self.dessine_menu(true); }
    }
    /// Flèches et Entrée. Rend l'appli à lancer, s'il y en a une.
    pub unsafe fn touche_menu(&mut self, v: VIRTUAL_KEY) -> Option<Epingle> {
        if self.mdp.is_some() { if v == VK_RETURN { self.wifi_valide(); } return None; }
        if !self.fige() { return None; }
        if self.menu.zone == Some(Zone::Recherche) {
            let n = self.trouvailles.len();
            if n == 0 { return None; }
            match v {
                VK_RETURN => return self.trouvailles.get(self.choix).map(|t| t.ep.clone()),
                VK_DOWN | VK_TAB => self.choix = (self.choix + 1) % n,
                VK_UP => self.choix = (self.choix + n - 1) % n,
                _ => return None,
            }
            self.dessine_menu(true);
            return None;
        }
        let (dem, l) = (self.menu.zone == Some(Zone::Demarrer), self.trouve());
        let pas = if dem { 2 } else { 1 };
        let max = l.len().saturating_sub(1);
        match v {
            VK_RETURN => { let e = l.get(self.choix)?.clone(); if dem { return (!self.filtre.is_empty()).then_some(e.1); } self.choisit(e.0); return None; }
            VK_DOWN => self.choix = (self.choix + pas).min(max), VK_UP => self.choix = self.choix.saturating_sub(pas),
            VK_RIGHT if dem => self.choix = (self.choix + 1).min(max), VK_LEFT if dem => self.choix = self.choix.saturating_sub(1),
            _ => return None,
        }
        self.dessine_menu(true);
        None
    }
    /// Premier clic : demande confirmation. Second clic : vrai.
    pub unsafe fn arme(&mut self, i: usize) -> bool {
        if i < 3 || self.arme == Some(i) { return true; }
        self.arme = Some(i);
        self.dessine_menu(true);
        false
    }
    unsafe fn m_demarrer(&mut self, r: R, p: (f32, f32)) {
        self.champ_recherche(R::new(r.x + 18.0, r.y + 18.0, r.w - 36.0, 40.0), "Chercher une appli");
        let px = (32.0 * self.menu.ech).round() as i32;
        let mut y = r.y + 72.0;
        let ep = self.ep.clone();
        let cherche = !self.filtre.is_empty();
        if !cherche && !ep.is_empty() {
            self.g.txt("Épinglées", R::new(r.x + 24.0, y, 200.0, 20.0), 12.0, 600, Al::G, bl(0.55));
            y += 26.0;
            let w = (r.w - 32.0) / 8.0;
            for (i, a) in ep.iter().take(24).enumerate() {
                let c = R::new(r.x + 16.0 + (i % 8) as f32 * w, y + (i / 8) as f32 * 76.0, w, 74.0);
                let s = c.has(p.0, p.1);
                if s { self.g.rr(c.inset(2.0), 12.0, bl(0.10)); }
                let ic = self.ic.prend(a, px);
                let act = s || !a.fens.is_empty() || self.tourne.contains(&a.cle);
                self.icone(ic, &format!("d{}", a.cle), &a.nom, R::new(c.cx() - 16.0, c.y + 9.0, 32.0, 32.0), act, if act { 1.0 } else { 0.75 });
                self.g.txt(&a.nom, R::new(c.x + 4.0, c.y + 47.0, c.w - 8.0, 18.0), 10.5, 500, Al::C, bl(if s { 1.0 } else { 0.78 }));
                if let Some(e) = &a.epingle { self.menu.zones.push((c, Action::Lance(e.clone()))); }
            }
            y += (ep.len().min(24)).div_ceil(8) as f32 * 76.0 + 10.0;
        }
        if !cherche && !self.toutes { self.m_recents(r, p, y); self.pied(r, p); return; }
        self.g.txt(if cherche { "Résultats" } else { "Toutes les applis" }, R::new(r.x + 24.0, y, 200.0, 20.0), 12.0, 600, Al::G, bl(0.55));
        if !cherche { self.bouton_toutes(r, p, y, "‹  Récents"); }
        y += 26.0;
        let l = self.trouve();
        let rangs = ((r.bottom() - 64.0 - y) / 42.0) as usize;
        let tot = l.len().div_ceil(2);
        // la ligne choisie au clavier reste visible
        if cherche && self.choix / 2 >= self.defile + rangs { self.defile = self.choix / 2 + 1 - rangs; }
        if cherche && self.choix / 2 < self.defile { self.defile = self.choix / 2; }
        self.defile = self.defile.min(tot.saturating_sub(rangs));
        if l.is_empty() { let t = if self.catalogue.lock().unwrap().is_empty() { "Lecture des applis…" } else { "Aucune appli trouvée" }; self.g.txt(t, R::new(r.x, y + 10.0, r.w, 40.0), 12.5, 500, Al::C, bl(0.55)); }
        let w = (r.w - 40.0) / 2.0;
        let pp = (24.0 * self.menu.ech).round() as i32;
        for (j, (_, e)) in l.iter().enumerate().skip(self.defile * 2).take(rangs * 2) {
            let k = j - self.defile * 2;
            let c = R::new(r.x + 16.0 + (k % 2) as f32 * w, y + (k / 2) as f32 * 42.0, w, 42.0);
            let s = c.has(p.0, p.1);
            if s || (cherche && j == self.choix) { self.g.rr(c.inset(1.5), 11.0, bl(if s { 0.12 } else { 0.08 })); }
            let a = Appli { cle: cle_epingle(e), nom: e.nom.clone(), epingle: Some(e.clone()), fens: vec![] };
            let ic = self.ic.prend(&a, pp);
            self.icone(ic, &a.cle, &a.nom, R::new(c.x + 11.0, c.y + 9.0, 24.0, 24.0), s || cherche, 1.0);
            self.g.txt(&e.nom, R::new(c.x + 46.0, c.y, c.w - 56.0, c.h), 13.0, 500, Al::G, bl(if s { 1.0 } else { 0.86 }));
            self.menu.zones.push((c, Action::Lance(e.clone())));
        }
        if tot > rangs { let h = rangs as f32 * 42.0; self.g.rr(R::new(r.right() - 10.0, y + h * self.defile as f32 / tot as f32, 3.0, (h * rangs as f32 / tot as f32).max(18.0)), 1.5, bl(0.3)); }
        self.pied(r, p);
    }
    pub unsafe fn bascule_toutes(&mut self) { self.toutes = !self.toutes; self.defile = 0; self.dessine_menu(true); }
    unsafe fn bouton_toutes(&mut self, r: R, p: (f32, f32), y: f32, t: &str) {
        let w = self.g.largeur(t, 12.0, 600) + 24.0;
        let c = R::new(r.right() - 18.0 - w, y - 3.0, w, 26.0);
        self.g.rr(c, 9.0, bl(if c.has(p.0, p.1) { 0.20 } else { 0.09 }));
        self.g.txt(t, c, 12.0, 600, Al::C, bl(0.92));
        self.menu.zones.push((c, Action::Toutes));
    }
    /// Applis, puis dossiers et fichiers récents côte à côte.
    unsafe fn m_recents(&mut self, r: R, p: (f32, f32), mut y: f32) {
        let q = self.recents.lock().unwrap().clone();
        let titre = |g: &mut Gfx, t: &str, x: f32, y: f32| g.txt(t, R::new(x, y, 220.0, 20.0), 12.0, 600, Al::G, bl(0.55));
        titre(&mut self.g, if q.applis.is_empty() { "Récents" } else { "Applis récentes" }, r.x + 24.0, y);
        self.bouton_toutes(r, p, y, "Toutes les applis  ›");
        y += 26.0;
        if !q.lu { self.g.txt("Lecture…", R::new(r.x, y + 10.0, r.w, 40.0), 12.5, 500, Al::C, bl(0.55)); return; }
        if !q.applis.is_empty() {
            let px = (32.0 * self.menu.ech).round() as i32;
            let w = (r.w - 32.0) / 8.0;
            for (i, e) in q.applis.iter().take(8).enumerate() {
                let c = R::new(r.x + 16.0 + i as f32 * w, y, w, 74.0);
                let s = c.has(p.0, p.1);
                if s { self.g.rr(c.inset(2.0), 12.0, bl(0.10)); }
                let a = Appli { cle: cle_epingle(e), nom: e.nom.clone(), epingle: Some(e.clone()), fens: vec![] };
                let act = s || self.ouv.iter().any(|o| epingle_de(o).map(|x| meme_appli(&x, e)).unwrap_or(false));
                let ic = self.ic.prend(&a, px);
                self.icone(ic, &format!("d{}", a.cle), &a.nom, R::new(c.cx() - 16.0, c.y + 9.0, 32.0, 32.0), act, if act { 1.0 } else { 0.75 });
                self.g.txt(&e.nom, R::new(c.x + 4.0, c.y + 47.0, c.w - 8.0, 18.0), 10.5, 500, Al::C, bl(if s { 1.0 } else { 0.78 }));
                self.menu.zones.push((c, Action::Lance(e.clone())));
            }
            y += 86.0;
        }
        let w = (r.w - 40.0) / 2.0;
        let rangs = ((r.bottom() - 62.0 - y - 26.0) / 40.0).max(0.0) as usize;
        if rangs == 0 { return; }
        let pp = (22.0 * self.menu.ech).round() as i32;
        for (k, (t, l, vide)) in [("Dossiers récents", &q.dossiers, "Aucun dossier récent"), ("Fichiers récents", &q.fichiers, "Aucun fichier récent")].into_iter().enumerate() {
            let x = r.x + 16.0 + k as f32 * (w + 8.0);
            titre(&mut self.g, t, x + 8.0, y);
            if l.is_empty() { self.g.txt(vide, R::new(x + 8.0, y + 26.0, w - 16.0, 34.0), 12.0, 500, Al::G, bl(0.4)); }
            for (i, (e, quand)) in l.iter().take(rangs).enumerate() {
                let c = R::new(x, y + 26.0 + i as f32 * 40.0, w, 40.0);
                let s = c.has(p.0, p.1);
                if s { self.g.rr(c.inset(1.5), 10.0, bl(0.12)); }
                let ext = e.nom.rsplit_once('.').map(|x| x.1.to_lowercase()).unwrap_or_default();
                let cle = if k == 0 { "type:dossier".into() } else if matches!(ext.as_str(), "exe" | "lnk" | "ico" | "url") { e.chemin.to_lowercase() } else { format!("type:{ext}") };
                let a = Appli { cle: cle.clone(), nom: e.nom.clone(), epingle: Some(e.clone()), fens: vec![] };
                let ic = self.ic.prend(&a, pp);
                self.icone(ic, &cle, &e.nom, R::new(c.x + 9.0, c.y + 9.0, 22.0, 22.0), s, if s { 1.0 } else { 0.85 });
                self.g.txt(&e.nom, R::new(c.x + 41.0, c.y, c.w - 112.0, c.h), 12.5, 500, Al::G, bl(if s { 1.0 } else { 0.86 }));
                self.g.txt(&recents::depuis(*quand), R::new(c.right() - 76.0, c.y, 66.0, c.h), 11.0, 500, Al::D, bl(0.42));
                self.menu.zones.push((c, Action::Lance(e.clone())));
            }
        }
    }
    /// Session et alimentation.
    unsafe fn pied(&mut self, r: R, p: (f32, f32)) {
        let b = r.bottom() - 56.0;
        self.g.trait_((r.x + 18.0, b), (r.right() - 18.0, b), bl(0.09), 1.0);
        self.pictogramme(21, R::new(r.x + 24.0, b + 18.0, 20.0, 20.0), false, 0.85);
        self.g.txt(&std::env::var("USERNAME").unwrap_or_default(), R::new(r.x + 54.0, b, 180.0, 56.0), 13.0, 600, Al::G, bl(0.9));
        let boutons = [(14, "Paramètres"), (18, "Verrouiller"), (6, "Veille"), (19, "Redémarrer"), (20, "Éteindre")];
        let mut dit = None;
        for (i, (ic, nom)) in boutons.iter().enumerate() {
            let c = R::new(r.right() - 18.0 - (5 - i) as f32 * 44.0, b + 8.0, 40.0, 40.0);
            let (s, a) = (c.has(p.0, p.1), self.arme == Some(i));
            if a { self.g.rr(c, 12.0, bl(0.95)); } else if s { self.g.rr(c, 12.0, bl(0.13)); }
            self.pictogramme(*ic, R::new(c.cx() - 10.0, c.cy() - 10.0, 20.0, 20.0), a, if a { 1.0 } else { 0.9 });
            if a { dit = Some(format!("{nom} : reclique pour confirmer")); } else if s && dit.is_none() { dit = Some(nom.to_string()); }
            self.menu.zones.push((c, Action::Energie(i)));
        }
        if let Some(t) = dit { self.g.txt(&t, R::new(r.x + 200.0, b, r.w - 200.0 - 5.0 * 44.0 - 30.0, 56.0), 12.0, 500, Al::D, bl(0.65)); }
    }
    unsafe fn champ_recherche(&mut self, c: R, invite: &str) {
        self.g.rr(c, 12.0, bl(0.10));
        loupe(&self.g, c.x + 18.0, c.cy(), 14.0, false);
        let vide = self.filtre.is_empty();
        let t = if vide { invite.to_string() } else { self.filtre.clone() };
        self.g.txt(&t, R::new(c.x + 36.0, c.y, c.w - 46.0, c.h), 13.0, 500, Al::G, bl(if vide { 0.45 } else { 0.97 }));
        let x = c.x + 36.0 + if vide { -2.0 } else { self.g.largeur(&t, 13.0, 500).min(c.w - 48.0) + 1.5 };
        self.g.rr(R::new(x, c.y + 11.0, 1.4, c.h - 22.0), 0.7, bl(0.8));
    }
    /// Ajoute l'appli du catalogue, ou la retire si elle est déjà là.
    pub unsafe fn choisit(&mut self, i: usize) {
        let e = self.catalogue.lock().unwrap().get(i).cloned();
        if let Some(e) = e { self.ajoute(e, true); }
    }
    pub unsafe fn ajoute(&mut self, e: Epingle, retire: bool) {
        let l = self.cfg.epingles.get_or_insert_with(Vec::new);
        match l.iter().position(|x| meme_appli(x, &e)) { Some(i) => if retire { l.remove(i); }, None => l.push(e) }
        if self.cfg_ok { config::ecrit(&self.cfg); }
        self.maj_fenetres();
        self.dessine_barres();
        if self.menu.zone.is_some() { self.dessine_menu(true); }
    }
    unsafe fn m_ajouter(&mut self, r: R, p: (f32, f32)) {
        self.champ_recherche(R::new(r.x + 14.0, r.y + 14.0, r.w - 28.0, 36.0), "Chercher une appli à ajouter");
        let l = self.trouve();
        if l.is_empty() { let t = if self.catalogue.lock().unwrap().is_empty() { "Lecture des applis…" } else { "Aucune appli trouvée" }; self.g.txt(t, R::new(r.x, r.y + 60.0, r.w, 40.0), 12.5, 500, Al::C, bl(0.55)); return; }
        if self.choix >= self.defile + LIGNES { self.defile = self.choix + 1 - LIGNES; }
        self.defile = self.defile.min(l.len().saturating_sub(LIGNES));
        let ep = self.cfg.epingles.clone().unwrap_or_default();
        let px = (24.0 * self.menu.ech).round() as i32;
        for (j, (i, e)) in l.iter().skip(self.defile).take(LIGNES).enumerate() {
            let c = R::new(r.x + 10.0, r.y + 58.0 + j as f32 * 40.0, r.w - 20.0, 40.0);
            let s = c.has(p.0, p.1);
            if s || (!self.filtre.is_empty() && j + self.defile == self.choix) { self.g.rr(c.inset(1.0), 10.0, bl(0.10)); }
            let a = Appli { cle: cle_epingle(e), nom: e.nom.clone(), epingle: Some(e.clone()), fens: vec![] };
            let ic = self.ic.prend(&a, px);
            self.icone(ic, &a.cle, &a.nom, R::new(c.x + 10.0, c.y + 8.0, 24.0, 24.0), s, 1.0);
            self.g.txt(&e.nom, R::new(c.x + 46.0, c.y, c.w - 86.0, c.h), 13.0, 500, Al::G, bl(if s { 1.0 } else { 0.86 }));
            let (x, y) = (c.right() - 20.0, c.cy());
            if ep.iter().any(|x| meme_appli(x, e)) {
                self.g.rond(x, y, 9.0, bl(0.95));
                self.g.poly(&[(x - 4.0, y + 0.2), (x - 1.2, y + 3.0), (x + 4.2, y - 3.2)], false, gris(0.05, 1.0), 1.7);
            } else { let co = bl(if s { 0.95 } else { 0.35 }); self.g.trait_((x - 4.5, y), (x + 4.5, y), co, 1.5); self.g.trait_((x, y - 4.5), (x, y + 4.5), co, 1.5); }
            self.menu.zones.push((c, Action::Choisit(*i)));
        }
        if l.len() > LIGNES {
            let (h, n) = (LIGNES as f32 * 40.0, l.len() as f32);
            self.g.rr(R::new(r.right() - 7.0, r.y + 58.0 + h * self.defile as f32 / n, 3.0, (h * LIGNES as f32 / n).max(18.0)), 1.5, bl(0.3));
        }
    }
    pub unsafe fn ouvre_menu(&mut self, n: usize, z: Zone) {
        if let Zone::Epinglee(c) | Zone::Ouverte(c) = &z {
            // appli fermée : rien à montrer
            if !self.appli(c).map(|a| self.vivante(a)).unwrap_or(false) { self.ferme_menu(); return; }
        }
        let premier = self.menu.zone.is_none();
        self.reg.details.store(z == Zone::Perf, Relaxed);
        if z == Zone::Perf { perf::reveille(); }
        self.volet = 0; self.mdp = None;
        if z == Zone::Reseau { let _ = self.rapo.send(rapides::Ordre::Lit); if let Some(o) = &self.sfo { let _ = o.bt.send(sansfil::OrdreBt::Lit); } }
        self.mois = 0;
        if z == Zone::Presse { self.defile = 0; }
        self.menu.zone = Some(z);
        self.menu.barre = n;
        self.menu.ech = self.barres[n].ech;
        self.menu.empreinte = 0;
        self.sortie = None;
        if premier { self.menu.ouvert = Some(Instant::now()); }
        self.menu.nb = 0;
        self.menu.vif = false;
        if matches!(self.menu.zone, Some(Zone::Epinglee(_) | Zone::Ouverte(_) | Zone::Groupe(_) | Zone::Son)) && self.cfg.activites { crate::activites::regarde(true); let _ = self.ordres.send(Ordre::Regarde); }
        self.dessine_menu(true);
        let _ = ShowWindow(self.menu.hwnd, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(self.menu.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        self.vignettes();
        self.anime = true;
        self.rythme = 16;
        SetTimer(Some(self.menu.hwnd), T_ANIME, 16, None);
    }
    /// Clic droit sur une appli cachée : son menu s'ouvre, le nôtre reste affiché derrière.
    pub fn gele(&mut self, pid: u32) { self.gele = Some((pid, Instant::now())); }
    unsafe fn menu_appli_ouvert(&mut self) -> bool {
        let Some((pid, t)) = self.gele else { return false };
        let s = t.elapsed().as_millis();
        if s < 900 { return true; }
        // menu classique de Windows, ou fenêtre visible dessinée par l'appli elle-même
        let classique = FindWindowW(w!("#32768"), None).map(|h| IsWindowVisible(h).as_bool()).unwrap_or(false);
        let f = GetForegroundWindow();
        let (mut p, mut r) = (0, RECT::default());
        GetWindowThreadProcessId(f, Some(&mut p));
        let _ = GetWindowRect(f, &mut r);
        let maison = p == pid && IsWindowVisible(f).as_bool() && r.right - r.left > 20 && r.bottom - r.top > 20;
        if s < 60_000 && (classique || maison) { return true; }
        self.gele = None;
        false
    }
    pub unsafe fn ferme_menu(&mut self) {
        self.gele = None;
        self.menage = None; self.bilan = None; self.mdp = None;
        if self.menu.zone == Some(Zone::Recherche) { self.oubli = Some(Instant::now()); self.trouvailles.clear(); }
        if self.menu.zone.take().is_none() { return; }
        crate::activites::regarde(false);
        self.menu.vif = false;
        self.reg.details.store(false, Relaxed);
        for v in self.menu.vignettes.drain(..) { let _ = DwmUnregisterThumbnail(v); }
        self.menu.vdef.clear();
        self.menu.vus.clear();
        let _ = ShowWindow(self.menu.vign, SW_HIDE);
        let _ = ShowWindow(self.menu.hwnd, SW_HIDE);
        let _ = KillTimer(Some(self.menu.hwnd), T_ANIME);
        self.menu.s = None; // rend la mémoire
        self.traine = None;
        self.anime = false;
        self.sortie = None;
    }
    pub unsafe fn tic_anime(&mut self) {
        if self.menu.zone.is_none() { return; }
        let entree = self.menu.ouvert.map(|t| t.elapsed().as_millis() < 190).unwrap_or(false);
        let mus = self.menu.zone == Some(Zone::Musique);
        if mus {
            self.dessine_menu(true);
            // rapide seulement quand quelque chose bouge vraiment
            let v = if entree || self.defile_titre { 16 } else { 200 };
            if v != self.rythme { self.rythme = v; SetTimer(Some(self.menu.hwnd), T_ANIME, v, None); }
        } else if entree { if self.menu.vif { self.dessine_menu(true); } else { self.pose_menu(); } }
        else if self.menu.vif { if self.rythme != 80 { self.rythme = 80; SetTimer(Some(self.menu.hwnd), T_ANIME, 80, None); } self.dessine_menu(true); }
        else if self.anime { self.anime = false; self.pose_menu(); let _ = KillTimer(Some(self.menu.hwnd), T_ANIME); }
    }
    /// Filet de sécurité : la souris est sur la barre, mais Windows ne l'a pas signalé.
    unsafe fn rattrape_survol(&mut self) {
        if self.suivi_souris { return; }
        let mut p = POINT::default();
        if GetCursorPos(&mut p).is_err() { return; }
        let Some((n, _)) = self.zone_en(p.x, p.y) else { return };
        if !self.barres[n].visible { return; }
        let h = WindowFromPoint(p);
        if !self.est_a_nous(h) {
            let mut c = [0u16; 96];
            let l = GetClassNameW(h, &mut c) as usize;
            config::journal(&format!("souris captée au-dessus de la barre par « {} »", String::from_utf16_lossy(&c[..l])));
            let _ = SetWindowPos(self.barres[n].hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        self.souris_bouge(self.barres[n].hwnd);
    }
    /// Contenu qui change tout seul (mesures, relevés, horloge).
    pub unsafe fn rafraichit(&mut self) {
        if self.en_jeu { return; }
        self.menage_recolte();
        self.rattrape_survol();
        self.alt_rafraichit();
        self.ile_nouvelles();
        self.dessine_barres();
        if self.menu.zone.is_some() && self.menu.zone != Some(Zone::Musique) && self.traine.is_none() {
            self.dessine_menu(true);
            if self.menu.vif && !self.anime { self.anime = true; self.rythme = 80; SetTimer(Some(self.menu.hwnd), T_ANIME, 80, None); }
        }
    }
    /// Appli ouverte, ou qui tourne sans fenêtre.
    fn vivante(&self, a: &Appli) -> bool { !a.fens.is_empty() || self.tourne.contains(&a.cle) }
    pub fn appli(&self, c: &str) -> Option<&Appli> { self.ep.iter().chain(&self.ouv).find(|a| a.cle == c) }

    unsafe fn pose_menu(&mut self) {
        let Some(s) = &self.menu.s else { return };
        // entrée : 170 ms de glissement vers le haut avec un fondu
        let t = if anime() { self.menu.ouvert.map(|t| t.elapsed().as_secs_f32() / 0.17).unwrap_or(1.0).min(1.0) } else { 1.0 };
        let e = 1.0 - (1.0 - t).powi(3);
        s.montre(self.menu.x, self.menu.y + ((1.0 - e) * 12.0 * self.menu.ech) as i32, (e * 255.0) as u8);
    }
    unsafe fn dessine_menu(&mut self, force: bool) {
        let Some(z) = self.menu.zone.clone() else { return };
        let ech = self.menu.ech;
        let ptr = ((self.souris.0 - self.menu.x) as f32 / ech - OMBRE, (self.souris.1 - self.menu.y) as f32 / ech - OMBRE);
        // hors animation, un mouvement de souris ne redessine que si l'élément survolé change
        if !force {
            let i = self.menu.zones.iter().rposition(|r| r.0.has(ptr.0 + OMBRE, ptr.1 + OMBRE)).map(|i| i as u64 + 1).unwrap_or(0) + 1;
            if i == self.menu.empreinte { return; }
            self.menu.empreinte = i;
        }
        self.menu.acts = match &z {
            Zone::Epinglee(c) | Zone::Ouverte(c) => self.appli(c).cloned().map(|a| self.activites(&a, None).into_iter().take(ACTIVITES).map(|x| (a.clone(), x)).collect()).unwrap_or_default(),
            Zone::Groupe(g) => self.activites_groupe(g),
            _ => vec![],
        };
        if z == Zone::Son { self.menu.mixeur = crate::activites::mixeur(); self.menu.vif = !self.menu.mixeur.is_empty(); }
        let (w, h) = self.taille(&z);
        let (tw, th) = (w + 2.0 * OMBRE, h + 2.0 * OMBRE);
        let (pw, ph) = ((tw * ech).round() as i32, (th * ech).round() as i32);
        let mut s = match self.menu.s.take() { Some(s) if s.w == pw && s.h == ph => s, _ => Surface::new(self.menu.hwnd, pw, ph) };
        let b = &self.barres[self.menu.barre.min(self.barres.len() - 1)];
        // Démarrer s'ouvre au milieu de l'écran, comme la barre ; les autres au-dessus de leur icône
        let cx = if matches!(z, Zone::Demarrer | Zone::Recherche | Zone::Reglages) { (b.rc.right - b.rc.left) as f32 / 2.0 / ech } else { b.zones.iter().find(|r| r.1 == z).map(|r| r.0.cx()).unwrap_or(0.0) };
        self.menu.x = (b.x + ((cx - tw / 2.0) * ech) as i32).clamp(b.rc.left, (b.rc.right - pw).max(b.rc.left));
        self.menu.y = b.y - ph + (OMBRE * ech) as i32;
        // la recherche garde son champ au même endroit et s'allonge vers le bas
        if z == Zone::Recherche { self.menu.y = b.rc.top + ((b.y - b.rc.top) as f32 * HAUT) as i32; }
        self.menu.w = tw; self.menu.h = th;
        self.menu.zones.clear();
        self.menu.vdef.clear();
        self.g.debut(&s, ech);
        let r = R::new(OMBRE, OMBRE, w, h);
        let p = (ptr.0 + OMBRE, ptr.1 + OMBRE);
        self.g.verre(r, 18.0, (self.cfg.opacite + 0.16).min(0.97));
        match &z {
            Zone::Perf if self.menage.is_some() => self.m_menage(r, p),
            Zone::Perf => self.m_perf(r, p),
            Zone::Ia => { self.m_ia(r, p); self.bouton_terminal(r, p) }
            Zone::Musique => self.m_musique(r, p),
            Zone::Heure => self.m_agenda(r, p),
            Zone::Ajouter => self.m_ajouter(r, p),
            Zone::Demarrer => self.m_demarrer(r, p),
            Zone::Recherche => self.m_recherche(r, p),
            Zone::Presse => self.m_presse(r, p),
            Zone::Son => self.m_son(r, p),
            Zone::Reglages => self.m_reglages(r, p),
            Zone::Reseau => self.m_reseau(r, p),
            Zone::Batterie => self.m_batterie(r),
            Zone::Groupe(g) => { let g = g.clone(); self.m_groupe(r, p, &g) }
            Zone::Cachees => self.m_cachees(r, p),
            Zone::Epinglee(c) | Zone::Ouverte(c) => { let c = c.clone(); self.m_fenetres(r, p, &c) }
        }
        self.g.fin(&mut s);
        self.menu.s = Some(s);
        self.pose_menu();
        if self.menu.vdef.iter().map(|v| v.0).ne(self.menu.vus.iter().copied()) || (!self.menu.vdef.is_empty() && self.menu.vpos != (self.menu.x, self.menu.y, (self.menu.w * 10.0) as i32)) { self.vignettes(); }
    }
    fn taille(&self, z: &Zone) -> (f32, f32) {
        match z {
            Zone::Perf if self.menage.is_some() => (372.0, 114.0 + (self.menage.as_ref().unwrap().len().clamp(1, MENAGE)) as f32 * 32.0),
            Zone::Perf => { let m = self.perf.lock().unwrap(); (372.0, 28.0 + (if m.gpu.is_some() { 3.0 } else { 2.0 }) * 58.0 + 48.0 + if m.top.is_empty() { 0.0 } else { 14.0 + m.top.len() as f32 * 24.0 } + 48.0 + if self.cfg.fond { 30.0 } else { 0.0 }) }
            Zone::Ia => { let l = self.ia.lock().unwrap(); (340.0, 24.0 + 46.0 + l.iter().map(haut_ia).sum::<f32>().max(48.0)) }
            Zone::Demarrer => { let b = &self.barres[self.menu.barre.min(self.barres.len() - 1)]; let hmax = (b.y - b.rc.top) as f32 / b.ech - 24.0; (680.0, 720.0f32.min(hmax)) }
            Zone::Recherche => (620.0, if self.filtre.is_empty() { 64.0 } else {
                let l = &self.trouvailles;
                let g = (0..l.len()).filter(|&i| i == 0 || cherche::section(l[i].genre) != cherche::section(l[i - 1].genre)).count();
                76.0 + g as f32 * 26.0 + l.len().max(1) as f32 * 42.0
            }),
            Zone::Ajouter => (340.0, 68.0 + LIGNES as f32 * 40.0),
            Zone::Musique => (400.0, 166.0),
            Zone::Groupe(g) => { let n = self.membres(g).len().max(1); let c = colonnes(n); let h = self.haut_activites(); let w = c as f32 * 84.0 + 20.0; (if h > 0.0 { w.max(300.0) } else { w }, n.div_ceil(c) as f32 * 78.0 + 42.0 + if h > 0.0 { h + 4.0 } else { 0.0 }) }
            Zone::Heure => (300.0, 326.0),
            Zone::Presse => (360.0, { let n = presse::nombre(); if n == 0 { 96.0 } else { 56.0 + n.min(COPIES) as f32 * 56.0 } }),
            Zone::Son => { let n = self.menu.mixeur.len(); (320.0, 60.0 + if n > 0 { n as f32 * 44.0 + 14.0 } else { 0.0 }) }
            Zone::Reglages => crate::reglages::taille(),
            Zone::Reseau => { let n = self.sf.lock().unwrap().appareils.len().min(3); (384.0, 300.0 + if self.rap.lock().unwrap().luminosite.is_some() { 38.0 } else { 0.0 } + if n > 0 { 32.0 + n as f32 * 44.0 } else { 0.0 }) }
            Zone::Batterie => (300.0, 134.0),
            Zone::Cachees => { let n = zone::liste().len().max(1); let c = colonnes(n); if zone::liste().is_empty() { (230.0, 52.0) } else { ((c as f32 * 40.0 + 20.0).max(170.0), n.div_ceil(c) as f32 * 40.0 + 38.0) } }
            Zone::Epinglee(c) | Zone::Ouverte(c) if self.menu.nb == 0 && self.appli(c).map(|a| a.fens.is_empty()).unwrap_or(true) => { let h = self.haut_activites(); (if h > 0.0 { 300.0 } else { 230.0 }, 104.0 + h) }
            Zone::Epinglee(c) | Zone::Ouverte(c) => { let n = self.appli(c).map(|a| a.fens.len()).unwrap_or(1).clamp(1, 5).max(self.menu.nb); let (tw, th) = tuile(n); (n as f32 * tw + 16.0, 8.0 + th + self.haut_activites() + 50.0) }
        }
    }

    unsafe fn m_perf(&mut self, r: R, p: (f32, f32)) {
        let m = self.perf.lock().unwrap().clone();
        let mut y = r.y + 14.0;
        let go = 1024.0f64.powi(3);
        let mut l: Vec<(&str, f32, String, VecDeque<f32>)> = vec![
            ("Processeur", m.cpu, m.cpu_w.map(|w| format!("{w:.0} W")).unwrap_or_default(), m.h_cpu.clone()),
            ("Mémoire", m.ram, format!("{} sur {} Go", virg(m.ram_util / go, 1), virg(m.ram_tot / go, 0)), m.h_ram.clone()),
        ];
        if let Some(g) = m.gpu {
            let mut d = vec![];
            if let Some(w) = m.gpu_w { d.push(format!("{w:.0} W")); }
            if let Some(t) = m.gpu_deg { d.push(format!("{t:.0} °C")); }
            if let Some(v) = m.vram.filter(|v| *v > 0.05 * go) { d.push(format!("{} Go", virg(v / go, 1))); }
            l.push(("Carte graphique", g, d.join("  ·  "), m.h_gpu.clone()));
        }
        self.menu.zones.push((r, Action::Gestionnaire));
        for (n, v, d, h) in l {
            self.g.txt(n, R::new(r.x + 20.0, y, 170.0, 20.0), 13.0, 600, Al::G, bl(0.92));
            self.g.txt(&d, R::new(r.x + 20.0, y + 20.0, 170.0, 18.0), 11.5, 500, Al::G, bl(0.55));
            self.g.txt(&format!("{v:.0} %"), R::new(r.right() - 82.0, y + 2.0, 62.0, 36.0), 21.0, 600, Al::D, bl(0.97));
            let c = R::new(r.x + 178.0, y + 4.0, 100.0, 34.0);
            if h.len() > 1 {
                let q: Vec<_> = h.iter().enumerate().map(|(i, v)| (c.right() - (h.len() - 1 - i) as f32 * c.w / 59.0, c.bottom() - v / 100.0 * c.h)).collect();
                let mut f = q.clone();
                f.push((c.right(), c.bottom())); f.push((q[0].0, c.bottom()));
                self.g.poly(&f, true, bl(0.10), 0.0);
                self.g.poly(&q, false, bl(0.85), 1.4);
                self.g.rond(c.right(), q[q.len() - 1].1, 2.4, bl(1.0));
            }
            y += 58.0;
        }
        self.g.trait_((r.x + 20.0, y), (r.right() - 20.0, y), bl(0.09), 1.0);
        let inf = [("Disque", m.disque.map(|d| format!("{d:.0} %")).unwrap_or("–".into())), ("Réception", debit(m.recu)), ("Envoi", debit(m.envoye))];
        let c = (r.w - 40.0) / 3.0;
        for (i, (n, v)) in inf.iter().enumerate() {
            let x = r.x + 20.0 + i as f32 * c;
            self.g.txt(n, R::new(x, y + 8.0, c, 15.0), 11.0, 500, Al::G, bl(0.5));
            self.g.txt(v, R::new(x, y + 23.0, c, 18.0), 12.5, 600, Al::G, bl(0.9));
        }
        y += 48.0;
        if !m.top.is_empty() {
            self.g.trait_((r.x + 20.0, y), (r.right() - 20.0, y), bl(0.09), 1.0);
            y += 7.0;
            for (n, c, b) in &m.top {
                self.g.txt(n.trim_end_matches(".exe"), R::new(r.x + 20.0, y, 178.0, 24.0), 12.0, 500, Al::G, bl(0.82));
                self.g.txt(&format!("{} %", virg(*c as f64, 1)), R::new(r.x + 196.0, y, 66.0, 24.0), 12.0, 500, Al::D, bl(0.65));
                let mo = *b as f64 / 1048576.0;
                self.g.txt(&if mo >= 1000.0 { format!("{} Go", virg(mo / 1024.0, 1)) } else { format!("{mo:.0} Mo") }, R::new(r.x + 262.0, y, 90.0, 24.0), 12.0, 500, Al::D, bl(0.65));
                y += 24.0;
            }
        }
        if self.cfg.fond {
            let c = self.lien.cout;
            let y = r.bottom() - 86.0;
            self.g.txt("Fond animé", R::new(r.x + 20.0, y, 100.0, 26.0), 12.0, 600, Al::G, bl(0.9));
            self.g.txt(&if c.pause > 0 { "en pause".into() } else { format!("{} % · GPU {:.0} % · {} Mo", virg(c.cpu as f64, 1), m.gpu_fond, c.ram / 1048576) }, R::new(r.x + 120.0, y, r.w - 140.0, 26.0), 12.0, 500, Al::D, bl(0.65));
        }
        let c = R::new(r.x + 14.0, r.bottom() - 52.0, r.w - 28.0, 38.0);
        self.g.rr(c, 12.0, bl(if c.has(p.0, p.1) { 0.18 } else { 0.09 }));
        self.g.txt("Nettoyer l'arrière-plan", c, 12.5, 600, Al::C, bl(0.95));
        self.menu.zones.push((c, Action::Menage));
    }
    fn reveille_moi(&self) -> impl Fn() + Send + 'static { let h = self.menu.hwnd.0 as isize; move || unsafe { let _ = PostMessageW(Some(hw(h)), WM_REVEIL, WPARAM(0), LPARAM(0)); } }
    pub unsafe fn menage_ouvre(&mut self) { self.bilan = Some(LECTURE.into()); self.menage = Some(vec![]); menage::demande_liste(self.cfg.menage.clone(), self.reveille_moi()); self.dessine_menu(true); }
    unsafe fn menage_recolte(&mut self) {
        let Some(r) = menage::rendu() else { return };
        // menu refermé entre-temps : plus rien à montrer
        if self.menage.is_none() { return; }
        match r {
            menage::Rendu::Liste(mut l) => { l.truncate(MENAGE); self.menage = Some(l); self.bilan = None; }
            menage::Rendu::Bilan(l, n, mem, refus) => {
                let mut t = if n == 0 { "Rien n'a pu être fermé".to_string() } else { format!("{n} appli{} fermée{} · {} libérés", if n > 1 { "s" } else { "" }, if n > 1 { "s" } else { "" }, poids(mem)) };
                if refus > 0 { t += &format!(" · {refus} refus"); }
                self.bilan = Some(t);
                // ce qui vient d'être fermé quitte la liste ; ce que Windows relance reviendra à la prochaine ouverture
                self.menage = Some(l.into_iter().filter(|a| !a.coche).collect());
            }
        }
    }
    pub unsafe fn menage_coche(&mut self, i: usize) {
        if let Some(l) = self.menage.as_mut().and_then(|l| l.get_mut(i)) {
            l.coche = !l.coche;
            self.cfg.menage.insert(l.cle.clone(), l.coche);
            if self.cfg_ok { config::ecrit(&self.cfg); }
        }
        self.bilan = None;
        self.dessine_menu(true);
    }
    pub unsafe fn menage_ferme(&mut self) {
        let Some(l) = self.menage.clone() else { return };
        if self.bilan.is_some() || !l.iter().any(|a| a.coche) { return; }
        self.bilan = Some("Fermeture…".into());
        menage::demande_fermeture(l, self.reveille_moi());
        self.dessine_menu(true);
    }
    unsafe fn m_menage(&mut self, r: R, p: (f32, f32)) {
        let l = self.menage.clone().unwrap_or_default();
        self.menu.zones.push((r, Action::Rien));
        self.g.txt("Applis en arrière-plan", R::new(r.x + 20.0, r.y + 14.0, 240.0, 20.0), 13.0, 600, Al::G, bl(0.95));
        self.g.txt("Coche ce qu'Îlots peut fermer. Il s'en souviendra.", R::new(r.x + 20.0, r.y + 33.0, r.w - 40.0, 16.0), 11.0, 500, Al::G, bl(0.55));
        let mut y = r.y + 56.0;
        if l.is_empty() && self.bilan.as_deref() != Some(LECTURE) { self.g.txt("Plus rien à fermer", R::new(r.x, y, r.w, 32.0), 12.0, 500, Al::C, bl(0.6)); }
        for (i, a) in l.iter().enumerate() {
            let c = R::new(r.x + 10.0, y, r.w - 20.0, 32.0);
            if c.has(p.0, p.1) { self.g.rr(c, 9.0, bl(0.09)); }
            let q = R::new(c.x + 11.0, c.cy() - 8.0, 16.0, 16.0);
            if a.coche {
                self.g.rr(q, 5.0, bl(0.95));
                self.g.poly(&[(q.x + 4.0, q.cy() + 0.3), (q.x + 7.0, q.cy() + 3.2), (q.x + 12.2, q.cy() - 3.2)], false, gris(0.05, 1.0), 1.8);
            } else { self.g.rr(q, 5.0, bl(0.30)); self.g.rr(q.inset(1.3), 3.8, gris(0.09, 1.0)); }
            self.g.txt(&a.nom, R::new(c.x + 38.0, c.y, c.w - 130.0, c.h), 12.0, 500, Al::G, bl(if a.coche { 0.95 } else { 0.62 }));
            self.g.txt(&poids(a.mem), R::new(c.right() - 88.0, c.y, 78.0, c.h), 12.0, 500, Al::D, bl(0.6));
            self.menu.zones.push((c, Action::Coche(i)));
            y += 32.0;
        }
        let c = R::new(r.x + 14.0, r.bottom() - 50.0, r.w - 28.0, 38.0);
        let n = l.iter().filter(|a| a.coche).count();
        if let Some(b) = self.bilan.clone() { self.g.txt(&b, c, 12.5, 600, Al::C, bl(0.95)); return; }
        let s = n > 0 && c.has(p.0, p.1);
        self.g.rr(c, 12.0, bl(if n == 0 { 0.06 } else if s { 1.0 } else { 0.90 }));
        let t = if n == 0 { "Rien de coché".into() } else { format!("Fermer {n} appli{} · {}", if n > 1 { "s" } else { "" }, poids(l.iter().filter(|a| a.coche).map(|a| a.mem).sum())) };
        self.g.txt(&t, c, 12.5, 600, Al::C, if n == 0 { bl(0.5) } else { gris(0.05, 1.0) });
        if n > 0 { self.menu.zones.push((c, Action::Balaie)); }
    }
    unsafe fn m_ia(&mut self, r: R, p: (f32, f32)) {
        let l = self.ia.lock().unwrap().clone();
        let mut y = r.y + 12.0;
        if l.is_empty() { self.g.txt("Aucune IA active dans le dossier « ia »", R::new(r.x, y, r.w, 48.0), 12.5, 500, Al::C, bl(0.6)); }
        for (i, u) in l.iter().enumerate() {
            let h = haut_ia(u);
            let c = R::new(r.x, y, r.w, h);
            if i > 0 { self.g.trait_((r.x + 20.0, y), (r.right() - 20.0, y), bl(0.09), 1.0); }
            if l.len() > 1 && c.has(p.0, p.1) { self.g.rr(R::new(c.x + 6.0, c.y + 2.0, c.w - 12.0, c.h - 4.0), 12.0, bl(0.05)); }
            self.menu.zones.push((c, if u.ouvrir.is_empty() { Action::Rien } else { Action::Ouvre(u.ouvrir.clone()) }));
            self.g.txt(&u.nom, R::new(r.x + 20.0, y + 6.0, 150.0, 22.0), 14.0, 600, Al::G, bl(0.96));
            if let Some(t) = u.releve.filter(|_| !u.fenetres.is_empty()) {
                let d = epoch() - t;
                self.g.txt(&if d < 90 { "à l’instant".into() } else { format!("relevé il y a {}", duree(d)) }, R::new(r.x + 140.0, y + 6.0, r.w - 160.0, 22.0), 11.0, 500, Al::D, bl(0.45));
            }
            if u.fenetres.is_empty() { self.g.txt(&u.aide, R::new(r.x + 20.0, y + 30.0, r.w - 40.0, 20.0), 11.5, 500, Al::G, bl(0.55)); }
            else if !u.note.is_empty() { self.g.txt(&u.note, R::new(r.x + 20.0, y + 25.0, r.w - 40.0, 18.0), 11.0, 500, Al::G, bl(0.5)); }
            let n = u.fenetres.len().min(4);
            for (j, f) in u.fenetres.iter().take(4).enumerate() {
                let cl = (r.w - 24.0) / n as f32;
                let c = R::new(r.x + 12.0 + j as f32 * cl, y + 50.0, cl, 130.0);
                let ray = (cl / 2.0 - 10.0).min(38.0);
                anneau(&self.g, c.cx(), c.y + 42.0, ray, 7.0, f.pct);
                self.g.txt(&f.pct.map(|v| format!("{v:.0} %")).unwrap_or("–".into()), R::new(c.x, c.y + 26.0, cl, 32.0), if n > 2 { 15.0 } else { 18.0 }, 700, Al::C, bl(0.98));
                self.g.txt(&f.nom, R::new(c.x, c.y + 87.0, cl, 18.0), 12.5, 600, Al::C, bl(0.9));
                let s = match (f.pct, f.raz) { (Some(_), Some(z)) => format!("reprend dans {}", duree(z - epoch())), (None, Some(_)) => "déjà remis à zéro".into(), _ => String::new() };
                self.g.txt(&s, R::new(c.x, c.y + 104.0, cl, 16.0), 11.0, 500, Al::C, bl(0.5));
            }
            if let Some((e, s)) = u.tokens { self.g.txt(&format!("Claude Code, 24 h : {} tokens envoyés, {} reçus", milliers(e), milliers(s)), R::new(r.x + 20.0, y + h - 24.0, r.w - 40.0, 18.0), 11.0, 500, Al::C, bl(0.5)); }
            y += h;
        }
    }
    unsafe fn bouton_terminal(&mut self, r: R, p: (f32, f32)) {
        let c = R::new(r.x + 14.0, r.bottom() - 52.0, r.w - 28.0, 38.0);
        let s = c.has(p.0, p.1);
        self.g.rr(c, 12.0, bl(if s { 0.18 } else { 0.09 }));
        self.pictogramme(15, R::new(c.x + 12.0, c.cy() - 9.0, 18.0, 18.0), false, 0.95);
        self.g.txt("Lancer Claude Code", R::new(c.x + 40.0, c.y, c.w - 60.0, c.h), 12.5, 600, Al::G, bl(0.95));
        self.menu.zones.push((c, Action::Terminal));
    }
    unsafe fn m_musique(&mut self, r: R, p: (f32, f32)) {
        let m = self.media.lock().unwrap().clone();
        let Some(m) = m else { self.g.txt("Rien en lecture", r, 13.0, 500, Al::C, bl(0.6)); return };
        let (pos, part) = (m.position(), if m.duree > 0.0 { (m.position() / m.duree) as f32 } else { 0.0 });
        self.menu.zones.push((R::new(r.x, r.y, r.w, 80.0), Action::Clic(Zone::Musique)));
        // titre net ; s'il est trop long, il marque une pause puis défile
        let rt = R::new(r.x + 22.0, r.y + 16.0, r.w - 44.0, 34.0);
        let lt = self.g.largeur(&m.titre, 23.0, 700);
        self.defile_titre = lt > rt.w;
        if self.defile_titre {
            let tour = lt + 60.0;
            let c = self.menu.ouvert.map(|t| t.elapsed().as_secs_f32()).unwrap_or(0.0) % (2.0 + tour / 32.0);
            self.g.txt_defile(&m.titre, rt, 23.0, 700, bl(0.98), (c - 2.0).max(0.0) * 32.0, tour);
        } else { self.g.txt(&m.titre, rt, 23.0, 700, Al::G, bl(0.98)); }
        self.g.txt(&m.artiste, R::new(r.x + 22.0, r.y + 50.0, r.w - 44.0, 22.0), 13.5, 500, Al::G, bl(0.62));
        let rv = R::new(r.x + 22.0, r.y + 84.0, r.w - 44.0, 22.0);
        let vise = rv.has(p.0, p.1) || self.traine == Some(Action::Position);
        let part = if self.traine == Some(Action::Position) { ((p.0 - rv.x) / rv.w).clamp(0.0, 1.0) } else { part };
        glissiere(&self.g, rv, part, vise, m.duree > 0.0);
        if m.duree > 0.0 { self.menu.zones.push((rv, Action::Position)); }
        let y = r.y + 114.0;
        self.g.txt(&chrono(pos), R::new(r.x + 22.0, y, 80.0, 34.0), 12.0, 500, Al::G, bl(0.6));
        if m.duree > 0.0 { self.g.txt(&chrono(m.duree), R::new(r.right() - 102.0, y, 80.0, 34.0), 12.0, 500, Al::D, bl(0.6)); }
        for (i, a) in [Action::Precedent, Action::Pause, Action::Suivant].into_iter().enumerate() {
            let c = R::new(r.cx() - 66.0 + i as f32 * 46.0, y - 3.0, 40.0, 40.0);
            let s = c.has(p.0, p.1);
            let (x, yy, d) = (c.cx(), c.cy(), 6.0);
            if i == 1 {
                self.g.rond(x, yy, if s { 20.0 } else { 19.0 }, bl(if s { 1.0 } else { 0.94 }));
                let n = gris(0.05, 1.0);
                if m.joue { for q in [-4.0, 1.4] { self.g.rr(R::new(x + q - 0.4, yy - 6.5, 3.4, 13.0), 1.0, n); } } else { self.g.poly(&[(x - 4.5, yy - 7.0), (x - 4.5, yy + 7.0), (x + 7.5, yy)], true, n, 0.0); }
            } else {
                if s { self.g.rond(x, yy, 18.0, bl(0.10)); }
                let q = if i == 0 { -1.0 } else { 1.0 };
                let co = bl(if s { 1.0 } else { 0.85 });
                self.g.poly(&[(x - q * d, yy - d), (x - q * d, yy + d), (x + q * d * 0.7, yy)], true, co, 0.0);
                self.g.trait_((x + q * d, yy - d + 1.0), (x + q * d, yy + d - 1.0), co, 1.8);
            }
            self.menu.zones.push((c, a));
        }
    }
    unsafe fn m_agenda(&mut self, r: R, p: (f32, f32)) {
        let t = heure();
        let (mut a, mut m) = (t.wYear as i32, t.wMonth as i32 - 1 + self.mois);
        a += m.div_euclid(12); m = m.rem_euclid(12);
        self.menu.zones.push((r, Action::Clic(Zone::Heure)));
        self.g.txt(&format!("{} {} {}", JOURS[t.wDayOfWeek as usize], t.wDay, MOIS[t.wMonth as usize - 1]), R::new(r.x + 20.0, r.y + 12.0, r.w - 40.0, 28.0), 17.0, 600, Al::G, bl(0.97));
        self.g.txt(&format!("{} {a}", MOIS[m as usize]), R::new(r.x + 20.0, r.y + 46.0, 170.0, 24.0), 12.5, 600, Al::G, bl(0.65));
        for (i, d) in [(-1, 58.0), (1, 30.0)] {
            let c = R::new(r.right() - d - 13.0, r.y + 45.0, 26.0, 26.0);
            let s = c.has(p.0, p.1);
            if s { self.g.rond(c.cx(), c.cy(), 13.0, bl(0.12)); }
            let e = i as f32 * 2.3;
            self.g.poly(&[(c.cx() - e, c.cy() - 4.5), (c.cx() + e, c.cy()), (c.cx() - e, c.cy() + 4.5)], false, bl(if s { 1.0 } else { 0.75 }), 1.6);
            self.menu.zones.push((c, Action::Mois(i)));
        }
        let w = (r.w - 32.0) / 7.0;
        for (i, j) in ["l", "m", "m", "j", "v", "s", "d"].iter().enumerate() { self.g.txt(j, R::new(r.x + 16.0 + i as f32 * w, r.y + 76.0, w, 22.0), 11.0, 600, Al::C, bl(0.42)); }
        let deb = jour_semaine(a, m + 1, 1);
        for j in 1..=jours_du_mois(a, m + 1) {
            let i = deb + j - 1;
            let c = R::new(r.x + 16.0 + (i % 7) as f32 * w, r.y + 100.0 + (i / 7) as f32 * 35.0, w, 34.0);
            let auj = self.mois == 0 && j == t.wDay as i32;
            if auj { self.g.rond(c.cx(), c.cy(), 15.0, bl(0.96)); }
            self.g.txt(&j.to_string(), c, 13.0, if auj { 700 } else { 500 }, Al::C, if auj { gris(0.04, 1.0) } else { bl(if i % 7 >= 5 { 0.5 } else { 0.88 }) });
        }
    }
    unsafe fn m_son(&mut self, r: R, p: (f32, f32)) {
        let (v, muet) = self.son.unwrap_or((0.0, true));
        self.melangeur(r, p);
        let r = R::new(r.x, r.y, r.w, 60.0);
        let c = R::new(r.x + 10.0, r.y + 10.0, 40.0, 40.0);
        haut_parleur(&self.g, c.cx(), c.cy(), 17.0, bl(0.92), self.son);
        self.menu.zones.push((c, Action::Muet));
        let b = R::new(r.x + 58.0, r.cy() - 11.0, r.w - 122.0, 22.0);
        glissiere(&self.g, b, v, !muet && (b.has(p.0, p.1) || self.traine == Some(Action::Volume)), !muet);
        self.g.txt(&format!("{:.0}", v * 100.0), R::new(r.right() - 54.0, r.y, 36.0, r.h), 14.0, 600, Al::D, bl(0.95));
        self.menu.zones.push((b, Action::Volume));
    }
    /// Volume de chaque appli qui a un son ouvert.
    unsafe fn melangeur(&mut self, r: R, p: (f32, f32)) {
        let l = self.menu.mixeur.clone();
        if l.is_empty() { return; }
        self.menu.zones.push((r, Action::Rien));
        self.g.trait_((r.x + 18.0, r.y + 60.0), (r.right() - 18.0, r.y + 60.0), bl(0.09), 1.0);
        let px = (22.0 * self.menu.ech).round() as i32;
        for (i, (cle, s)) in l.iter().enumerate() {
            let y = r.y + 67.0 + i as f32 * 44.0;
            let a = self.ep.iter().chain(&self.ouv).find(|a| Self::cle_son(a).as_deref() == Some(cle)).cloned();
            let nom = a.as_ref().map(|a| a.nom.clone()).unwrap_or_else(|| { let mut c = cle.chars(); c.next().map(|x| x.to_uppercase().chain(c).collect()).unwrap_or_default() });
            let c = R::new(r.x + 12.0, y + 4.0, 36.0, 36.0);
            if c.has(p.0, p.1) { self.g.rr(c, 10.0, bl(0.12)); }
            match &a { Some(a) => { let ic = self.ic.prend(a, px); self.icone(ic, &format!("m{}", a.cle), &a.nom, R::new(c.cx() - 11.0, c.cy() - 11.0, 22.0, 22.0), !s.muet, if s.muet { 0.4 } else { 1.0 }); } None => haut_parleur(&self.g, c.cx(), c.cy(), 15.0, bl(0.85), Some((s.vol, s.muet))) }
            self.menu.zones.push((c, Action::MuetDe(cle.clone())));
            self.g.txt(&nom, R::new(r.x + 58.0, y + 3.0, r.w - 150.0, 17.0), 11.5, 600, Al::G, bl(if s.muet { 0.5 } else { 0.92 }));
            self.g.txt(&if s.muet { "muet".to_string() } else { format!("{:.0}", s.vol * 100.0) }, R::new(r.right() - 64.0, y + 3.0, 46.0, 17.0), 11.0, 600, Al::D, bl(0.6));
            let b = R::new(r.x + 58.0, y + 20.0, r.w - 116.0, 18.0);
            let act = Action::VolumeDe(cle.clone());
            glissiere(&self.g, b, s.vol, !s.muet && (b.has(p.0, p.1) || self.tire(&act)), !s.muet);
            self.menu.zones.push((b, act));
            self.egaliseur(r.right() - 40.0, y + 29.0, 13.0, Some(s.niveau), !s.muet && s.entendu);
        }
    }
    /// Réglages rapides : bascules directes et raccourcis vers les options de Windows.
    /// Une ligne par appareil : cliquer le connecte ou le déconnecte.
    unsafe fn ligne_appareil(&mut self, c: R, p: (f32, f32), a: &sansfil::Appareil) {
        let s = c.has(p.0, p.1);
        let cours = self.sf.lock().unwrap().actif(&a.id);
        if s { self.g.rr(c, 12.0, bl(0.10)); }
        self.g.rond(c.x + 23.0, c.cy(), 15.0, bl(if a.connecte { 0.92 } else { 0.12 }));
        appareil(&self.g, a.genre, c.x + 23.0, c.cy(), 17.0, if a.connecte { gris(0.05, 1.0) } else { bl(0.9) });
        let d = if cours { if a.connecte { "Déconnexion…".into() } else { "Connexion…".into() } } else if a.connecte { a.pile.map(|v| format!("Connecté · {v} %")).unwrap_or("Connecté".into()) } else if a.audio { "Déconnecté".into() } else { "Allume-le pour le connecter".to_string() };
        self.g.txt(&a.nom, R::new(c.x + 48.0, c.y + 4.0, c.w - 150.0, 19.0), 12.5, 600, Al::G, bl(0.96));
        self.g.txt(&d, R::new(c.x + 48.0, c.y + 22.0, c.w - 150.0, 16.0), 10.5, 500, Al::G, bl(0.55));
        if a.agit() && !cours { self.pastille(R::new(c.right() - 96.0, c.cy() - 13.0, 88.0, 26.0), if a.connecte { "Déconnecter" } else { "Connecter" }, s); }
        self.menu.zones.push((c, if a.agit() && !cours { Action::Appareil(a.id.clone()) } else { Action::Rien }));
    }
    unsafe fn pastille(&mut self, c: R, t: &str, on: bool) {
        self.g.rr(c, c.h / 2.0, bl(if on { 0.92 } else { 0.12 }));
        self.g.txt(t, c, 11.0, 600, Al::C, if on { gris(0.05, 1.0) } else { bl(0.85) });
    }
    pub unsafe fn volet(&mut self, n: u8) {
        self.volet = n; self.defile = 0; self.mdp = None;
        if let Some(o) = &self.sfo { if n == 1 { let _ = o.wifi.send(sansfil::OrdreWifi::Lit); } if n == 2 { let _ = o.bt.send(sansfil::OrdreBt::Lit); } }
        self.dessine_menu(true);
    }
    pub unsafe fn bt(&mut self, o: sansfil::OrdreBt) { if let Some(s) = &self.sfo { let _ = s.bt.send(o); } }
    /// Clic sur un réseau. Vrai s'il faut le clavier, pour un mot de passe.
    pub unsafe fn wifi_choisit(&mut self, ssid: &str) -> bool {
        let Some(n) = self.sf.lock().unwrap().reseaux.iter().find(|n| n.ssid == ssid).cloned() else { return false };
        let Some(o) = &self.sfo else { return false };
        if n.connecte { let _ = o.wifi.send(sansfil::OrdreWifi::Deconnecte); }
        else if !n.profil.is_empty() || !n.protege { let _ = o.wifi.send(sansfil::OrdreWifi::Connecte(n, None)); }
        else if n.entreprise() { lance("ms-availablenetworks:".into(), String::new()); }
        else { self.mdp_vu = false; self.mdp = Some((n, String::new())); self.dessine_menu(true); return true; }
        self.dessine_menu(true);
        false
    }
    pub unsafe fn wifi_valide(&mut self) {
        // une clé WPA fait au moins 8 caractères
        if self.mdp.as_ref().map(|m| m.1.chars().count() < 8).unwrap_or(true) { return; }
        if let (Some((n, m)), Some(o)) = (self.mdp.take(), &self.sfo) { let _ = o.wifi.send(sansfil::OrdreWifi::Connecte(n, Some(m))); }
        self.dessine_menu(true);
    }
    /// Listes des réseaux ou des appareils, à la place de l'accueil du menu.
    unsafe fn m_volet(&mut self, r: R, p: (f32, f32)) {
        let wifi = self.volet == 1;
        let ret = R::new(r.x + 10.0, r.y + 9.0, 150.0, 30.0);
        if ret.has(p.0, p.1) { self.g.rr(R::new(ret.x, ret.y, 34.0, ret.h), 10.0, bl(0.12)); }
        self.g.poly(&[(ret.x + 19.0, ret.cy() - 5.0), (ret.x + 14.0, ret.cy()), (ret.x + 19.0, ret.cy() + 5.0)], false, bl(0.9), 1.7);
        self.g.txt(if wifi { "Wi-Fi" } else { "Bluetooth" }, R::new(ret.x + 38.0, ret.y, 110.0, ret.h), 14.0, 600, Al::G, bl(0.96));
        self.menu.zones.push((ret, Action::Volet(0)));
        let etat = { let e = self.rap.lock().unwrap(); if wifi { e.wifi } else { e.bluetooth } };
        if let Some(on) = etat {
            let c = R::new(r.right() - 58.0, r.y + 14.0, 40.0, 21.0);
            self.g.rr(c, 10.5, bl(if on { 0.92 } else { 0.18 }));
            self.g.rond(if on { c.right() - 10.5 } else { c.x + 10.5 }, c.cy(), 7.0, if on { gris(0.05, 1.0) } else { bl(0.9) });
            self.menu.zones.push((c, Action::Tuile(if wifi { 0 } else { 1 })));
        }
        let pied = R::new(r.x + 12.0, r.bottom() - 42.0, r.w - 24.0, 32.0);
        let absent = self.sf.lock().unwrap().wifi_absent;
        let (aff, dit, cherche, refus) = { let e = self.sf.lock().unwrap(); ((e.appareils.clone(), e.proches.clone(), e.reseaux.clone()), e.dit().map(str::to_string), e.cherche, e.wifi_refuse) };
        let a = R::new(pied.x + 4.0, pied.y + 2.0, 158.0, 28.0);
        let b = R::new(pied.right() - 122.0, pied.y + 2.0, 118.0, 28.0);
        self.pastille(a, if wifi { "Actualiser" } else if cherche { "Recherche en cours…" } else { "Ajouter un appareil" }, a.has(p.0, p.1) && !cherche);
        self.pastille(b, "Plus d'options", b.has(p.0, p.1));
        self.menu.zones.push((a, if wifi { Action::Volet(1) } else if cherche { Action::Rien } else { Action::Decouvre }));
        self.menu.zones.push((b, Action::Ouvre(if wifi { "ms-settings:network-wifi" } else { "ms-settings:bluetooth" }.into())));
        let mut y = r.y + 46.0;
        if let Some(t) = &dit { self.g.txt(t, R::new(r.x + 20.0, y, r.w - 40.0, 22.0), 11.5, 500, Al::G, bl(0.75)); y += 24.0; }
        if etat == Some(false) { self.g.txt(if wifi { "Le Wi-Fi est coupé" } else { "Le Bluetooth est coupé" }, R::new(r.x, y + 30.0, r.w, 30.0), 12.5, 500, Al::C, bl(0.55)); return; }
        if let Some((n, m)) = self.mdp.clone() {
            self.g.txt(&format!("Mot de passe de « {} »", n.ssid), R::new(r.x + 20.0, y + 8.0, r.w - 40.0, 22.0), 13.0, 600, Al::G, bl(0.95));
            let c = R::new(r.x + 20.0, y + 38.0, r.w - 40.0, 38.0);
            self.g.rr(c, 12.0, bl(0.12));
            self.g.bord(c.inset(0.5), 11.5, bl(0.35), 1.0);
            let vu = self.mdp_vu;
            let (t, gras, place) = if vu { (13.5, 500, c.w - 66.0) } else { (15.0, 600, c.w - 66.0) };
            let mut pts: String = if vu { m.clone() } else { "•".repeat(m.chars().count()) };
            // trop long : on garde la fin, là où l'on tape
            let mut l = if pts.is_empty() { 0.0 } else { self.g.largeur(&pts, t, gras) };
            while l > place { pts.remove(0); l = self.g.largeur(&pts, t, gras); }
            self.g.txt(if m.is_empty() { "8 caractères au moins" } else { &pts }, R::new(c.x + 14.0, c.y, c.w - 58.0, c.h), if m.is_empty() { 12.5 } else { t }, if m.is_empty() { 500 } else { gras }, Al::G, bl(if m.is_empty() { 0.4 } else { 0.97 }));
            self.g.rr(R::new(c.x + 13.0 + l, c.y + 11.0, 1.5, 16.0), 0.7, bl(0.9));
            let o = R::new(c.right() - 38.0, c.y + 3.0, 34.0, c.h - 6.0);
            let so = o.has(p.0, p.1);
            if so { self.g.rr(o, 9.0, bl(0.14)); }
            oeil(&self.g, o.cx(), o.cy(), 17.0, bl(if so || vu { 0.95 } else { 0.6 }), vu);
            self.menu.zones.push((o, Action::Oeil));
            let pret = m.chars().count() >= 8;
            let v = R::new(c.right() - 120.0, c.bottom() + 12.0, 120.0, 30.0);
            let x = R::new(v.x - 98.0, v.y, 90.0, 30.0);
            self.pastille(v, "Se connecter", pret);
            self.pastille(x, "Annuler", x.has(p.0, p.1));
            self.menu.zones.push((v, Action::Valide));
            self.menu.zones.push((x, Action::Volet(1)));
            return;
        }
        let (app, proches, res) = aff;
        let place = (((pied.y - 4.0 - y) / 44.0) as usize).max(1);
        // réseaux, ou appareils connus puis appareils à portée
        let total = if wifi { res.len() } else { app.len() + proches.len() };
        self.defile = self.defile.min(total.saturating_sub(place));
        if total == 0 {
            self.g.txt(if wifi { if refus { "Windows demande d'activer la localisation pour lister les réseaux" } else if absent { "Pas de carte Wi-Fi sur ce PC" } else { "Recherche des réseaux…" } } else { "Aucun appareil enregistré" }, R::new(r.x + 20.0, y + 30.0, r.w - 40.0, 30.0), 12.0, 500, Al::C, bl(0.6));
            if wifi && refus { let c = R::new(r.cx() - 60.0, y + 70.0, 120.0, 30.0); self.pastille(c, "Autoriser", c.has(p.0, p.1)); self.menu.zones.push((c, Action::Ouvre("ms-settings:privacy-location".into()))); }
            return;
        }
        for i in self.defile..total.min(self.defile + place) {
            let c = R::new(r.x + 12.0, y, r.w - 24.0, 42.0);
            y += 44.0;
            if !wifi && i < app.len() { self.ligne_appareil(c, p, &app[i]); continue; }
            let s = c.has(p.0, p.1);
            if s { self.g.rr(c, 12.0, bl(0.10)); }
            let (nom, sous, id, bouton) = if wifi { let n = &res[i]; (n.ssid.clone(), if n.connecte { "Connecté" } else if !n.profil.is_empty() { "Enregistré" } else if n.entreprise() { "Identifiants demandés" } else if n.protege { "Protégé" } else { "Ouvert, sans protection" }, n.ssid.clone(), if n.connecte { "Déconnecter" } else { "Connecter" }) } else { let d = &proches[i - app.len()]; (d.1.clone(), "À portée, pas encore ajouté", d.0.clone(), "Ajouter") };
            let cours = self.sf.lock().unwrap().actif(&id);
            let on = wifi && res[i].connecte;
            self.g.rond(c.x + 23.0, c.cy(), 15.0, bl(if on { 0.92 } else { 0.12 }));
            let co = if on { gris(0.05, 1.0) } else { bl(0.9) };
            if wifi { ondes_wifi(&self.g, c.x + 23.0, c.cy() + 6.0, 16.0, co, res[i].signal); } else { appareil(&self.g, sansfil::Genre::Autre, c.x + 23.0, c.cy(), 17.0, co); }
            self.g.txt(&nom, R::new(c.x + 48.0, c.y + 4.0, c.w - 150.0, 19.0), 12.5, 600, Al::G, bl(0.96));
            self.g.txt(if cours { "Connexion…" } else { sous }, R::new(c.x + 48.0, c.y + 22.0, c.w - 150.0, 16.0), 10.5, 500, Al::G, bl(0.55));
            if !cours { self.pastille(R::new(c.right() - 96.0, c.cy() - 13.0, 88.0, 26.0), bouton, s); }
            self.menu.zones.push((c, if cours { Action::Rien } else if wifi { Action::Wifi(id) } else { Action::Associe(id) }));
        }
        if total > place { let h = place as f32 * 44.0; let y0 = y - h; self.g.rr(R::new(r.right() - 7.0, y0 + h * self.defile as f32 / total as f32, 3.0, (h * place as f32 / total as f32).max(18.0)), 1.5, bl(0.3)); }
    }
    unsafe fn m_reseau(&mut self, r: R, p: (f32, f32)) {
        if self.volet > 0 { return self.m_volet(r, p); }
        let m = self.perf.lock().unwrap().clone();
        let e = self.rap.lock().unwrap().clone();
        let nom = match m.reseau { Reseau::Aucun => "Hors ligne".into(), _ if !e.reseau.is_empty() => e.reseau.clone(), Reseau::Wifi => "Wi-Fi".to_string(), Reseau::Cable => "Câble réseau".into() };
        self.g.txt(&nom, R::new(r.x + 20.0, r.y + 12.0, 170.0, 24.0), 14.0, 600, Al::G, bl(0.96));
        self.g.txt(&format!("↓ {}   ↑ {}", debit(m.recu), debit(m.envoye)), R::new(r.x + 180.0, r.y + 12.0, r.w - 200.0, 24.0), 11.5, 500, Al::D, bl(0.55));
        self.menu.zones.push((R::new(r.x, r.y, r.w, 44.0), Action::Clic(Zone::Reseau)));
        // l'icône allume ou éteint, le reste de la tuile ouvre la liste
        let w = (r.w - 32.0 - 8.0) / 2.0;
        let app = self.sf.lock().unwrap().appareils.clone();
        let relies: Vec<&str> = app.iter().filter(|a| a.connecte).map(|a| a.nom.as_str()).collect();
        for i in 0..2 {
            let c = R::new(r.x + 16.0 + i as f32 * (w + 8.0), r.y + 46.0, w, 58.0);
            let rond = R::new(c.x, c.y, 52.0, c.h);
            let etat = if i == 0 { e.wifi } else { e.bluetooth };
            let on = etat == Some(true);
            let s = c.has(p.0, p.1);
            self.g.rr(c, 15.0, bl(if s && !rond.has(p.0, p.1) { 0.16 } else { 0.08 }));
            self.g.rond(c.x + 29.0, c.cy(), 18.0, if on { bl(if rond.has(p.0, p.1) { 1.0 } else { 0.92 }) } else { bl(if rond.has(p.0, p.1) { 0.28 } else { 0.14 }) });
            self.pictogramme(match (i, etat) { (0, Some(false)) => 17, (1, Some(false)) => 16, _ => i }, R::new(c.x + 19.0, c.cy() - 10.0, 20.0, 20.0), on, 1.0);
            let sous = if etat == Some(false) { "Désactivé".into() } else if i == 0 { if m.reseau == Reseau::Wifi { match m.signal { Some(0 | 1) => "Signal faible".into(), Some(2) => "Signal moyen".into(), Some(_) => "Signal excellent".into(), None => nom.clone() } } else { "Voir les réseaux".into() } } else if relies.is_empty() { "Voir les appareils".into() } else if relies.len() > 1 { format!("{} appareils reliés", relies.len()) } else { relies[0].to_string() };
            self.g.txt(rapides::TUILES[i].0, R::new(c.x + 55.0, c.y + 10.0, c.w - 78.0, 20.0), 12.5, 600, Al::G, bl(0.96));
            self.g.txt(&sous, R::new(c.x + 55.0, c.y + 29.0, c.w - 78.0, 17.0), 10.5, 500, Al::G, bl(0.55));
            chevron(&self.g, c.right() - 15.0, c.cy(), bl(if s { 0.9 } else { 0.4 }));
            self.menu.zones.push((c, Action::Volet(i as u8 + 1)));
            self.menu.zones.push((rond, Action::Tuile(i)));
        }
        let mut y = r.y + 112.0;
        if !app.is_empty() {
            self.g.txt("Appareils Bluetooth", R::new(r.x + 20.0, y, 200.0, 24.0), 11.0, 600, Al::G, bl(0.5));
            if let Some(t) = self.sf.lock().unwrap().dit().map(str::to_string) { self.g.txt(&t, R::new(r.x + 140.0, y, r.w - 160.0, 24.0), 10.5, 500, Al::D, bl(0.7)); }
            y += 26.0;
            for a in app.iter().take(3) { self.ligne_appareil(R::new(r.x + 12.0, y, r.w - 24.0, 42.0), p, a); y += 44.0; }
            y += 6.0;
        }
        let (w, h) = ((r.w - 32.0 - 4.0 * 6.0) / 5.0, 58.0);
        for (k, i) in (2..rapides::TUILES.len()).enumerate() {
            let t = &rapides::TUILES[i];
            let c = R::new(r.x + 16.0 + (k % 5) as f32 * (w + 6.0), y + (k / 5) as f32 * (h + 6.0), w, h);
            let s = c.has(p.0, p.1);
            let actif = i == 2 && e.sombre;
            self.g.rr(c, 13.0, if actif { bl(if s { 1.0 } else { 0.92 }) } else { bl(if s { 0.16 } else { 0.08 }) });
            self.pictogramme(t.1, R::new(c.cx() - 10.0, c.y + 9.0, 20.0, 20.0), actif, if actif { 1.0 } else { 0.92 });
            let court = match i { 2 => "Sombre", 3 => "Avion", 4 => "Partage", 6 => "Nuit", 8 => "Notifs", 11 => "Accès", _ => t.0 };
            self.g.txt(court, R::new(c.x, c.y + 34.0, c.w, 18.0), 10.5, 600, Al::C, gris(if actif { 0.05 } else { 1.0 }, 0.9));
            self.menu.zones.push((c, Action::Tuile(i)));
        }
        y += 2.0 * (h + 6.0) + 6.0;
        let vol = self.son.unwrap_or((0.0, true));
        for (ic, v, a) in [(12, e.luminosite.map(|l| l as f32 / 100.0), Action::Luminosite), (13, Some(vol.0), Action::Volume)] {
            let Some(v) = v else { continue };
            self.pictogramme(ic, R::new(r.x + 20.0, y + 8.0, 18.0, 18.0), false, 0.85);
            let c = R::new(r.x + 50.0, y + 6.0, r.w - 104.0, 22.0);
            glissiere(&self.g, c, v, c.has(p.0, p.1) || self.traine.as_ref() == Some(&a), true);
            self.g.txt(&format!("{:.0}", v * 100.0), R::new(r.right() - 50.0, y + 6.0, 30.0, 22.0), 12.0, 600, Al::D, bl(0.8));
            self.menu.zones.push((c, a));
            y += 38.0;
        }
    }
    unsafe fn pictogramme(&mut self, i: usize, r: R, noir: bool, a: f32) {
        let k = graine(&format!("picto{i}{noir}"));
        self.g.image_ou(k, || rapides::pictogramme(i, noir), r, a);
    }
    unsafe fn m_batterie(&mut self, r: R) {
        let b = self.batterie.unwrap_or_default();
        self.menu.zones.push((r, Action::Clic(Zone::Batterie)));
        self.g.txt("Batterie", R::new(r.x + 20.0, r.y + 12.0, 120.0, 22.0), 14.0, 600, Al::G, bl(0.96));
        self.g.txt(&format!("{} %", b.pct), R::new(r.right() - 110.0, r.y + 14.0, 90.0, 34.0), 24.0, 600, Al::D, bl(0.97));
        // branché sans charger : pleine, ou limite de charge réglée par le fabricant (GHelper, MyASUS...)
        let s = if b.charge { "En charge" } else if b.secteur && b.pct >= 99 { "Pleine, sur secteur" } else if b.secteur { "Sur secteur, charge en pause" } else { "Sur batterie" };
        self.g.txt(s, R::new(r.x + 20.0, r.y + 34.0, r.w - 130.0, 18.0), 11.5, 500, Al::G, bl(0.55));
        let j = R::new(r.x + 20.0, r.y + 64.0, r.w - 40.0, 6.0);
        self.g.rr(j, 3.0, bl(0.15));
        self.g.rr(R::new(j.x, j.y, (j.w * b.pct as f32 / 100.0).max(6.0), 6.0), 3.0, bl(0.92));
        let t = b.temps.filter(|t| *t < 48 * 3600).map(duree);
        let l = [
            (if b.charge { "Vitesse de recharge" } else { "Consommation" }, b.watts.filter(|_| b.charge || !b.secteur).map(|w| format!("{} W", virg(w.abs() as f64, 1)))),
            (if b.secteur { "Temps avant 100 %" } else { "Temps restant" }, if b.secteur && !b.charge { None } else { t }),
        ];
        for (i, (n, v)) in l.into_iter().enumerate() {
            let x = r.x + 20.0 + i as f32 * (r.w - 40.0) / 2.0;
            self.g.txt(n, R::new(x, r.y + 82.0, (r.w - 40.0) / 2.0, 16.0), 11.0, 500, Al::G, bl(0.5));
            self.g.txt(&v.unwrap_or("–".into()), R::new(x, r.y + 99.0, (r.w - 40.0) / 2.0, 22.0), 14.5, 600, Al::G, bl(0.95));
        }
    }
    unsafe fn m_cachees(&mut self, r: R, p: (f32, f32)) {
        let l = zone::liste();
        if l.is_empty() { self.g.txt("Aucune appli cachée", r, 12.5, 500, Al::C, bl(0.6)); return; }
        let n = colonnes(l.len());
        let ech = self.menu.ech;
        let px = (20.0 * ech).round() as i32;
        let mut dit = String::new();
        for (i, ic) in l.iter().enumerate() {
            let c = R::new(r.cx() - n as f32 * 20.0 + (i % n) as f32 * 40.0, r.y + 10.0 + (i / n) as f32 * 40.0, 40.0, 40.0);
            let s = c.has(p.0, p.1);
            if s { self.g.rr(c.inset(2.0), 10.0, bl(0.13)); dit = ic.nom.lines().next().unwrap_or("").to_string(); }
            // logo du programme, net à la taille exacte ; l'image envoyée par l'appli (souvent 16 px) seulement
            // quand elle porte une information (plusieurs icônes pour une appli) ou qu'il n'y a pas mieux
            let seule = l.iter().filter(|x| x.pid == ic.pid).count() == 1;
            let logo = if seule && !ic.exe.is_empty() {
                let a = Appli { cle: format!("zone:{}", ic.exe.to_lowercase()), nom: ic.nom.clone(), epingle: None, fens: vec![Fen { h: 0, titre: String::new(), exe: ic.exe.clone(), aumid: String::new(), ecran: 0 }] };
                self.ic.prend(&a, px).map(|x| (a.cle, x))
            } else { None };
            let coul = s || !self.cfg.icones_noir_et_blanc;
            let vue = |k: u64, x: &(Img, Img)| if coul { (k | 1, x.0.clone()) } else { (k & !1, x.1.clone()) };
            // calé sur les pixels réels de l'écran, sans quoi l'image devient floue
            let cadre = |t: f32| R::new(((c.cx() - t / 2.0) * ech).round() / ech, ((c.cy() - t / 2.0) * ech).round() / ech, t, t);
            if let Some((cle, x)) = logo { let (k, im) = vue(graine(&cle), &x); self.g.image(k, &im, cadre(px as f32 / ech), if coul { 1.0 } else { 0.85 }); }
            else if let Some((k, im)) = &ic.img {
                let t = (im.0.w as f32 / ech).clamp(16.0, 20.0);
                let (k, im) = vue(graine(&format!("zone{k}")), im); self.g.image(k, &im, cadre(t), if coul { 1.0 } else { 0.85 });
            }
            else { self.g.txt(&ic.nom.chars().next().unwrap_or('?').to_uppercase().to_string(), c, 14.0, 600, Al::C, bl(0.85)); }
            self.menu.zones.push((c, Action::Cachee(ic.hwnd, ic.id)));
        }
        self.g.txt(&dit, R::new(r.x + 10.0, r.bottom() - 26.0, r.w - 20.0, 20.0), 11.0, 500, Al::C, bl(0.65));
    }
    fn haut_activites(&self) -> f32 { self.menu.acts.iter().map(|x| crate::activites::haut(&x.1) + 6.0).sum() }
    pub fn menu_zone(&mut self, r: R, a: Action) { self.menu.zones.push((r, a)); }
    pub fn tire(&self, a: &Action) -> bool { self.traine.as_ref() == Some(a) }
    unsafe fn m_fenetres(&mut self, r: R, p: (f32, f32), cle: &str) {
        let Some(a) = self.appli(cle).cloned() else { return };
        let cb = R::new(r.x + 12.0, r.bottom() - 48.0, r.w - 24.0, 36.0);
        let sb = cb.has(p.0, p.1);
        let nom = if a.nom.chars().count() > 22 { a.nom.chars().take(21).collect::<String>() + "…" } else { a.nom.clone() };
        self.g.rr(cb, 11.0, bl(if sb { 0.92 } else { 0.09 }));
        self.g.txt(&if a.fens.len() > 1 { format!("Tout fermer ({})", a.fens.len()) } else { format!("Quitter {nom}") }, cb, 12.5, 600, Al::C, if sb { gris(0.05, 1.0) } else { bl(0.92) });
        if a.fens.is_empty() {
            self.g.txt(&nom, R::new(r.x + 18.0, r.y + 10.0, r.w - 36.0, 20.0), 13.0, 600, Al::G, bl(0.95));
            self.g.txt("Tourne en arrière-plan", R::new(r.x + 18.0, r.y + 29.0, r.w - 36.0, 17.0), 11.0, 500, Al::G, bl(0.55));
        }
        self.menu.zones.push((cb, Action::Quitte(a.cle.clone())));
        let l: Vec<_> = self.menu.acts.iter().map(|x| x.1.clone()).collect();
        self.menu.vif = l.iter().any(crate::activites::vif);
        let mut y = r.bottom() - 50.0 - self.haut_activites();
        for x in &l {
            let c = R::new(r.x + 12.0, y, r.w - 24.0, crate::activites::haut(x));
            if let Some(f) = a.fens.first() { self.menu.zones.push((c, Action::Fenetre(f.h))); }
            self.carte_activite(c, p, &a, x);
            y += c.h + 6.0;
        }
        // la largeur ne rétrécit pas : la fenêtre suivante vient se placer sous la souris
        self.menu.nb = self.menu.nb.max(a.fens.len().min(5));
        let (tw, th) = tuile(self.menu.nb);
        for (i, f) in a.fens.iter().take(5).enumerate() {
            let c = R::new(r.x + 8.0 + i as f32 * tw, r.y + 8.0, tw, th);
            let s = c.has(p.0, p.1);
            if s { self.g.rr(c, 12.0, bl(0.09)); }
            self.menu.zones.push((c, Action::Fenetre(f.h)));
            self.g.txt(&f.titre, R::new(c.x + 12.0, c.y + 6.0, c.w - 50.0, 22.0), 12.0, 500, Al::G, bl(0.88));
            let v = R::new(c.x + 10.0, c.y + 32.0, tw - 20.0, th - 42.0);
            self.g.rr(v, 8.0, gris(0.0, 0.35));
            // fenêtre réduite : la pochette du morceau, sinon l'icône
            if IsIconic(hw(f.h)).as_bool() || crate::activites::essai() {
                let im = l.iter().find_map(|x| if let crate::activites::Act::Media(m) = x { Some(m.clone()) } else { None });
                if !(i == 0 && match im { Some(m) => self.grande_pochette(&m, v), None => false }) {
                    let px = (44.0 * self.menu.ech).round() as i32;
                    match self.ic.prend(&a, px) { Some(im) => self.g.image(graine(&format!("alt{}", a.cle)) | 1, &im.0, R::new(v.cx() - 22.0, v.cy() - 22.0, 44.0, 44.0), 0.9), None => self.g.txt(&a.nom, v, 12.0, 500, Al::C, bl(0.35)) }
                }
            }
            self.menu.vdef.push((f.h, v));
            // croix toujours visible, avec une zone de clic plus large que le dessin
            let b = R::new(c.right() - 36.0, c.y, 36.0, 32.0);
            let sb = b.has(p.0, p.1);
            let (x, y, d, co) = (b.cx() + 1.0, b.cy() + 1.0, 3.8, if sb { gris(0.05, 1.0) } else { bl(if s { 0.95 } else { 0.6 }) });
            self.g.rond(x, y, 11.0, bl(if sb { 0.95 } else if s { 0.16 } else { 0.08 }));
            self.g.trait_((x - d, y - d), (x + d, y + d), co, 1.5);
            self.g.trait_((x - d, y + d), (x + d, y - d), co, 1.5);
            self.menu.zones.push((b, Action::Ferme(f.h)));
        }
    }
    unsafe fn m_presse(&mut self, r: R, p: (f32, f32)) {
        let (l, courant) = presse::liste();
        self.menu.zones.push((r, Action::Rien));
        self.g.txt("Presse-papiers", R::new(r.x + 20.0, r.y + 12.0, 200.0, 24.0), 13.0, 600, Al::G, bl(0.95));
        if l.is_empty() {
            self.g.txt("Ce que tu copies apparaîtra ici", R::new(r.x, r.y + 42.0, r.w, 36.0), 12.0, 500, Al::C, bl(0.55));
            return;
        }
        let c = R::new(r.right() - 98.0, r.y + 11.0, 84.0, 26.0);
        self.g.rr(c, 9.0, bl(if c.has(p.0, p.1) { 0.20 } else { 0.08 }));
        self.g.txt("Tout effacer", c, 11.5, 600, Al::C, bl(0.88));
        self.menu.zones.push((c, Action::EffaceTout));
        self.defile = self.defile.min(l.len().saturating_sub(COPIES));
        let px = (28.0 * self.menu.ech).round() as i32;
        for (j, i) in l.iter().skip(self.defile).take(COPIES).enumerate() {
            let c = R::new(r.x + 8.0, r.y + 46.0 + j as f32 * 56.0, r.w - 16.0, 56.0);
            let s = c.has(p.0, p.1);
            if s { self.g.rr(c.inset(1.5), 12.0, bl(0.11)); }
            // à gauche : l'image elle-même, l'icône du fichier, ou des lignes de texte
            let q = R::new(c.x + 9.0, c.y + 9.0, 56.0, 38.0);
            self.g.rr(q, 8.0, bl(0.07));
            match (i.genre, &i.mini) {
                (presse::Genre::Image, Some(m)) => {
                    let k = ((q.w - 4.0) / m.w as f32).min((q.h - 4.0) / m.h as f32);
                    let (w, h) = (m.w as f32 * k, m.h as f32 * k);
                    self.g.image(graine(&format!("presse{}", i.id)), m, R::new(q.cx() - w / 2.0, q.cy() - h / 2.0, w, h), 1.0);
                }
                (presse::Genre::Fichiers, _) => {
                    let ext = i.fichier.rsplit('\\').next().and_then(|n| n.rsplit_once('.')).map(|x| x.1.to_lowercase()).unwrap_or_default();
                    let cle = if ext.is_empty() || matches!(ext.as_str(), "exe" | "lnk" | "ico" | "url") { i.fichier.to_lowercase() } else { format!("type:{ext}") };
                    let a = Appli { cle: cle.clone(), nom: i.titre.clone(), epingle: Some(Epingle { chemin: i.fichier.clone(), ..Default::default() }), fens: vec![] };
                    let ic = self.ic.prend(&a, px);
                    self.icone(ic, &cle, &i.titre, R::new(q.cx() - 14.0, q.cy() - 14.0, 28.0, 28.0), s, 1.0);
                }
                _ => for (k, w) in [26.0, 34.0, 18.0].into_iter().enumerate() { let y = q.cy() + (k as f32 - 1.0) * 8.0; self.g.trait_((q.cx() - 17.0, y), (q.cx() - 17.0 + w, y), bl(if s { 0.75 } else { 0.45 }), 2.0); },
            }
            let ici = i.id == courant;
            let fin = if s || ici { 38.0 } else { 14.0 };
            self.g.txt(&i.titre, R::new(c.x + 76.0, c.y + 9.0, c.w - 76.0 - fin, 20.0), 12.5, 500, Al::G, bl(if s || ici { 1.0 } else { 0.86 }));
            let d = format!("{} · {}", if ici { "Copié" } else { &i.detail }, recents::depuis(i.quand));
            self.g.txt(&d, R::new(c.x + 76.0, c.y + 29.0, c.w - 76.0 - fin, 17.0), 11.0, 500, Al::G, bl(if ici { 0.80 } else { 0.48 }));
            self.menu.zones.push((c, Action::Recopie(i.id)));
            let (x, y) = (c.right() - 21.0, c.cy());
            if s {
                let b = R::new(x - 14.0, y - 14.0, 28.0, 28.0);
                let sb = b.has(p.0, p.1);
                let (k, co) = (3.4, if sb { gris(0.05, 1.0) } else { bl(0.8) });
                self.g.rond(x, y, 10.0, bl(if sb { 0.95 } else { 0.12 }));
                self.g.trait_((x - k, y - k), (x + k, y + k), co, 1.5);
                self.g.trait_((x - k, y + k), (x + k, y - k), co, 1.5);
                self.menu.zones.push((b, Action::Efface(i.id)));
            } else if ici {
                self.g.rond(x, y, 9.0, bl(0.95));
                self.g.poly(&[(x - 4.0, y + 0.2), (x - 1.2, y + 3.0), (x + 4.2, y - 3.2)], false, gris(0.05, 1.0), 1.7);
            }
        }
        if l.len() > COPIES {
            let (h, n) = (COPIES as f32 * 56.0, l.len() as f32);
            self.g.rr(R::new(r.right() - 6.0, r.y + 46.0 + h * self.defile as f32 / n, 3.0, (h * COPIES as f32 / n).max(18.0)), 1.5, bl(0.3));
        }
    }
    /// Aperçus en direct fournis par Windows, dans une fenêtre posée sur le menu.
    unsafe fn vignettes(&mut self) {
        for v in self.menu.vignettes.drain(..) { let _ = DwmUnregisterThumbnail(v); }
        let m = &mut self.menu;
        m.vus = m.vdef.iter().map(|v| v.0).collect();
        m.vpos = (m.x, m.y, (m.w * 10.0) as i32);
        if m.vdef.is_empty() { let _ = ShowWindow(m.vign, SW_HIDE); return; }
        let e = m.ech;
        let (w, h) = ((m.w * e) as i32, (m.h * e) as i32);
        let _ = SetWindowPos(m.vign, Some(HWND_TOPMOST), m.x, m.y, w, h, SWP_NOACTIVATE);
        let rg = CreateRectRgn(0, 0, 0, 0);
        for (f, r) in &m.vdef {
            if IsIconic(hw(*f)).as_bool() { continue; }
            let Ok(t) = DwmRegisterThumbnail(m.vign, hw(*f)) else { continue };
            let sz = DwmQueryThumbnailSourceSize(t).unwrap_or_default();
            if sz.cx <= 0 || sz.cy <= 0 { let _ = DwmUnregisterThumbnail(t); continue; }
            // tient dans le cadre sans déformer
            let k = (r.w / sz.cx as f32).min(r.h / sz.cy as f32);
            let (tw, th) = (sz.cx as f32 * k, sz.cy as f32 * k);
            let q = R::new(r.cx() - tw / 2.0, r.cy() - th / 2.0, tw, th);
            let rc = RECT { left: (q.x * e) as i32, top: (q.y * e) as i32, right: (q.right() * e) as i32, bottom: (q.bottom() * e) as i32 };
            let _ = DwmUpdateThumbnailProperties(t, &DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY, rcDestination: rc, opacity: 255, fVisible: TRUE, ..Default::default() });
            let c = (14.0 * e) as i32;
            let q = CreateRoundRectRgn(rc.left, rc.top, rc.right + 1, rc.bottom + 1, c, c);
            CombineRgn(Some(rg), Some(rg), Some(q), RGN_OR);
            let _ = DeleteObject(q.into());
            m.vignettes.push(t);
        }
        let vide = m.vignettes.is_empty();
        SetWindowRgn(m.vign, Some(rg), true);
        let _ = ShowWindow(m.vign, if vide { SW_HIDE } else { SW_SHOWNOACTIVATE });
    }

    // ---- clics ----
    pub fn action_menu(&self, x: i32, y: i32) -> Action {
        let e = self.menu.ech;
        // cliente = image entière, ombre comprise
        let (px, py) = (x as f32 / e, y as f32 / e);
        self.menu.zones.iter().rev().find(|z| z.0.has(px, py)).map(|z| z.1.clone()).unwrap_or(Action::Rien)
    }
    pub fn zone_ecran(&self, x: i32, y: i32) -> Option<Zone> { self.zone_en(x, y).map(|z| z.1) }
    pub unsafe fn commence_glisse(&mut self, a: Action) { SetCapture(self.menu.hwnd); self.traine = Some(a.clone()); self.glisse(&a); }
    fn part_glisse(&self, a: &Action) -> Option<f32> {
        let r = self.menu.zones.iter().find(|z| &z.1 == a)?.0;
        let x = (self.souris.0 - self.menu.x) as f32 / self.menu.ech;
        Some(((x - r.x) / r.w).clamp(0.0, 1.0))
    }
    unsafe fn glisse(&mut self, a: &Action) {
        let mut p = POINT::default();
        if GetCursorPos(&mut p).is_ok() { self.souris = (p.x, p.y); }
        if *a == Action::Volume { if let Some(v) = self.part_glisse(a) { self.volume(v); } }
        if *a == Action::Luminosite { if let Some(v) = self.part_glisse(a) { let n = (v * 100.0).round().max(1.0) as u8; let mut e = self.rap.lock().unwrap(); if e.luminosite != Some(n) { e.luminosite = Some(n); let _ = self.rapo.send(rapides::Ordre::Luminosite(n)); } } }
        if let Action::VolumeDe(c) = a { if let Some(v) = self.part_glisse(a) { crate::activites::regle(c.clone(), crate::activites::Reglage::Volume(v)); } }
        if let Action::Regle(i) = a { if let Some(v) = self.part_glisse(a) { self.regle_curseur(*i, v); } }
        self.dessine_menu(true);
    }
    pub unsafe fn redessine_menu(&mut self) { if self.menu.zone.is_some() { self.dessine_menu(true); } }
    unsafe fn fin_glisse(&mut self, a: Action) {
        self.traine = None;
        let _ = ReleaseCapture();
        if matches!(a, Action::Regle(_)) { self.fin_curseur(); }
        if a == Action::Position {
            if let Some(v) = self.part_glisse(&a) {
                let mut m = self.media.lock().unwrap();
                if let Some(m) = m.as_mut().filter(|m| m.duree > 0.0) { m.pos = v as f64 * m.duree; m.releve = Some(Instant::now()); let _ = self.ordres.send(Ordre::Va(m.pos)); }
            }
        }
    }
    pub unsafe fn volume(&mut self, v: f32) {
        self.audio.fixe(v);
        self.son = self.audio.volume().or(self.son.map(|_| (v, false)));
        self.dessine_barres();
        if matches!(self.menu.zone, Some(Zone::Son | Zone::Reseau)) { self.dessine_menu(true); }
    }
    pub unsafe fn molette(&mut self, d: i32, z: Option<Zone>) {
        let z = z.or_else(|| self.menu.zone.clone());
        if self.menu.zone == Some(Zone::Recherche) || self.mdp.is_some() { return; }
        if self.menu.zone == Some(Zone::Reseau) && self.volet > 0 { self.defile = if d > 0 { self.defile.saturating_sub(1) } else { self.defile + 1 }; self.dessine_menu(true); return; }
        if self.fige() { self.arme = None; let q = if self.menu.zone == Some(Zone::Demarrer) { 2 } else { 3 }; self.defile = if d > 0 { self.defile.saturating_sub(q) } else { self.defile + q }; self.dessine_menu(true); return; }
        match z {
            Some(Zone::Son) | Some(Zone::Musique) => { let v = self.son.map(|s| s.0).unwrap_or(0.0); self.volume((v * 50.0).round() / 50.0 + d.signum() as f32 * 0.02); }
            Some(Zone::Presse) if self.menu.zone == Some(Zone::Presse) => { self.defile = if d > 0 { self.defile.saturating_sub(1) } else { self.defile + 1 }; self.dessine_menu(true); }
            Some(Zone::Heure) if self.menu.zone == Some(Zone::Heure) => { self.mois -= d.signum(); self.dessine_menu(true); }
            _ => {}
        }
    }
    pub unsafe fn change_mois(&mut self, d: i32) { self.mois += d; self.dessine_menu(true); }
    pub unsafe fn maj_batterie(&mut self) {
        use windows::Win32::System::Power::*;
        let mut s = SYSTEM_POWER_STATUS::default();
        if GetSystemPowerStatus(&mut s).is_err() || s.BatteryFlag & 128 != 0 || s.BatteryFlag == 255 || s.BatteryLifePercent > 100 { self.batterie = None; return; }
        let mut b = Batterie { pct: s.BatteryLifePercent, secteur: s.ACLineStatus == 1, ..Default::default() };
        let mut e = SYSTEM_BATTERY_STATE::default();
        if CallNtPowerInformation(SystemBatteryState, None, 0, Some(&mut e as *mut _ as _), std::mem::size_of::<SYSTEM_BATTERY_STATE>() as u32).is_ok() && e.BatteryPresent {
            b.charge = e.Charging;
            // débit en milliwatts, négatif quand la batterie se vide ; 0x80000000 = inconnu
            let brut = e.Rate as i32;
            if brut != i32::MIN && brut != 0 {
                let w = brut as f32 / 1000.0;
                // lissé sur une dizaine de secondes, sinon les durées sautent sans arrêt
                b.watts = Some(match &self.batterie { Some(Batterie { watts: Some(a), charge, .. }) if *charge == b.charge => a + (w - a) * 0.12, _ => w });
                let (max, reste) = (e.MaxCapacity as f32 / 1000.0, e.RemainingCapacity as f32 / 1000.0);
                let w = b.watts.unwrap();
                if b.charge && w > 0.5 && max > reste { b.temps = Some(((max - reste) / w * 3600.0) as i64); }
                if !b.secteur && w < -0.3 { b.temps = Some((reste / -w * 3600.0) as i64); }
            }
        }
        if b.temps.is_none() && !b.secteur && s.BatteryLifeTime != u32::MAX { b.temps = Some(s.BatteryLifeTime as i64); }
        self.batterie = Some(b);
    }
    pub unsafe fn maj_son(&mut self) {
        self.maj_batterie();
        // le volume se lit chaque seconde ; la sortie par défaut, toutes les trois, ou dès qu'elle ne répond plus
        self.tic_son = self.tic_son.wrapping_add(1);
        self.son = if self.tic_son % 3 == 1 { None } else { self.audio.volume() };
        if self.son.is_none() { self.audio.suit(); self.son = self.audio.volume(); }
    }
    pub fn epingle(&mut self, cle: &str) {
        if !self.cfg_ok { return; }
        let l = self.cfg.epingles.get_or_insert_with(Vec::new);
        if let Some(i) = l.iter().position(|e| cle_epingle(e) == cle) { l.remove(i); }
        else if let Some(e) = self.ouv.iter().find(|a| a.cle == cle).and_then(epingle_de) { l.push(e); }
        config::ecrit(&self.cfg);
    }
    // ---- groupes et déplacement ----
    pub fn groupes(&self) -> Vec<String> { let mut v: Vec<String> = vec![]; for a in &self.ep { if let Some(e) = &a.epingle { if !e.groupe.is_empty() && !v.contains(&e.groupe) { v.push(e.groupe.clone()); } } } v }
    /// La principale activité de chaque appli du groupe, trois au plus. Sons et notifications restent dans l'aperçu de l'appli.
    fn activites_groupe(&self, g: &str) -> Vec<(Appli, crate::activites::Act)> {
        use crate::activites::Act::*;
        self.membres(g).into_iter().filter_map(|a| self.activites(&a, None).into_iter().find(|x| matches!(x, Media(_) | Appel { .. } | Tel(_) | Avance(..))).map(|x| (a, x))).take(ACTIVITES).collect()
    }
    fn membres(&self, g: &str) -> Vec<Appli> { self.ep.iter().filter(|a| a.epingle.as_ref().map(|e| e.groupe == g).unwrap_or(false)).cloned().collect() }
    /// Ce que montre la barre : chaque épingle seule, et chaque groupe en une seule case (clé « g:nom »).
    fn cases(&self) -> Vec<Appli> {
        let mut v: Vec<Appli> = vec![];
        for a in &self.ep {
            let g = a.epingle.as_ref().map(|e| e.groupe.clone()).unwrap_or_default();
            if g.is_empty() { v.push(a.clone()); continue; }
            let k = format!("g:{g}");
            match v.iter_mut().find(|x| x.cle == k) { Some(x) => x.fens.extend(a.fens.iter().cloned()), None => v.push(Appli { cle: k, nom: g, epingle: None, fens: a.fens.clone() }) }
        }
        v
    }
    /// Réécrit l'ordre et les groupes des épingles.
    fn range(&mut self, l: Vec<Vec<Epingle>>) {
        self.cfg.epingles = Some(l.into_iter().flatten().collect());
        if self.cfg_ok { config::ecrit(&self.cfg); }
        unsafe { self.maj_fenetres(); self.redessine_tout(); }
    }
    fn paquets(&self) -> Vec<(String, Vec<Epingle>)> {
        self.cases().into_iter().map(|c| {
            let l = match c.cle.strip_prefix("g:") { Some(g) => self.membres(g).into_iter().filter_map(|a| a.epingle).collect(), None => c.epingle.clone().into_iter().collect() };
            (c.cle, l)
        }).collect()
    }
    fn nom_neuf(&self, l: &[&Epingle]) -> String {
        let jeux = ["steam", "epic", "battle", "riot", "ubisoft", "ea ", "ea app", "gog", "xbox", "rockstar", "minecraft", "itch"];
        let base = if l.iter().all(|e| { let n = e.nom.to_lowercase(); jeux.iter().any(|j| n.starts_with(j)) || n == "ea" }) { "Jeux" } else { "Groupe" };
        let pris = self.groupes();
        (1..).map(|i| if i == 1 { base.to_string() } else { format!("{base} {i}") }).find(|n| !pris.contains(n)).unwrap()
    }
    /// Met une appli dans un groupe ; `None` : un nouveau groupe. Vide : la sort de son groupe.
    pub fn groupe_appli(&mut self, cle: &str, g: Option<&str>) {
        let mut l = self.paquets();
        let Some(mut e) = self.ep.iter().find(|a| a.cle == cle).and_then(|a| a.epingle.clone()) else { return };
        let neuf = self.nom_neuf(&[&e]);
        let ancien = format!("g:{}", e.groupe);
        let pos = l.iter().position(|x| x.0 == cle || x.0 == ancien).unwrap_or(l.len());
        for x in &mut l { x.1.retain(|y| cle_epingle(y) != cle); }
        let vide = l.get(pos).map(|x| x.1.is_empty()).unwrap_or(true);
        e.groupe = g.map(|s| s.to_string()).unwrap_or(neuf);
        match l.iter_mut().find(|x| !e.groupe.is_empty() && x.0 == format!("g:{}", e.groupe) && !x.1.is_empty()) {
            Some(x) => x.1.push(e),
            None => { let p = if vide { pos } else { pos + 1 }.min(l.len()); l.insert(p, (String::new(), vec![e])); }
        }
        self.range(l.into_iter().map(|x| x.1).collect());
    }
    /// Renomme un groupe ; nom vide : le dissout.
    pub fn renomme_groupe(&mut self, g: &str, neuf: &str) {
        let mut l = self.paquets();
        for e in l.iter_mut().flat_map(|x| &mut x.1) { if e.groupe == g { e.groupe = neuf.into(); } }
        self.range(l.into_iter().map(|x| x.1).collect());
    }
    /// Bouton enfoncé sur une icône : ce sera un clic, ou un déplacement si la souris bouge.
    pub unsafe fn prend(&mut self, x: i32, y: i32) -> bool {
        let Some((barre, z)) = self.zone_en(x, y) else { return false };
        let cle = match z { Zone::Epinglee(c) | Zone::Ouverte(c) => c, Zone::Groupe(g) => format!("g:{g}"), _ => return false };
        self.prise = Some(Prise { barre, cle, x0: x, actif: false });
        true
    }
    fn cible(&self) -> Option<Cible> {
        let p = self.prise.as_ref().filter(|p| p.actif)?;
        let b = self.barres.get(p.barre)?;
        let (x, y) = ((self.souris.0 - b.x) as f32 / b.ech, (self.souris.1 - b.y) as f32 / b.ech);
        if y < -60.0 { return None; }
        let l: Vec<(R, String)> = b.zones.iter().filter_map(|(r, z)| match z { Zone::Epinglee(c) => Some((*r, c.clone())), Zone::Groupe(g) => Some((*r, format!("g:{g}"))), _ => None }).collect();
        let (Some(a), Some(f)) = (l.first(), l.last()) else { return Some(Cible::Insere(0)) };
        if x < a.0.x - 60.0 || x > f.0.right() + 60.0 { return None; }
        if x < a.0.x { return Some(Cible::Insere(0)); }
        for (i, (r, c)) in l.iter().enumerate() {
            if x >= r.right() { continue; }
            let q = (x - r.x) / r.w;
            // au milieu d'une autre icône : on groupe ; sur les bords : on insère
            if (0.28..0.72).contains(&q) && *c != p.cle && !p.cle.starts_with("g:") { return Some(Cible::Groupe(c.clone())); }
            return Some(Cible::Insere(if q < 0.5 { i } else { i + 1 }));
        }
        Some(Cible::Insere(l.len()))
    }
    /// Bouton relâché. Vrai si c'était un déplacement, et non un clic.
    pub unsafe fn lache(&mut self) -> bool {
        let c = self.cible();
        let Some(p) = self.prise.take() else { return false };
        if !p.actif { return false; }
        self.tait = self.zone_souris();
        let mut l = self.paquets();
        let pos = l.iter().position(|x| x.0 == p.cle);
        let pris: Vec<Epingle> = match pos { Some(i) => l[i].1.clone(), None => self.ouv.iter().find(|a| a.cle == p.cle).and_then(epingle_de).into_iter().collect() };
        match c {
            Some(Cible::Insere(i)) if !pris.is_empty() => {
                let i = match pos { Some(q) => { l.remove(q); if q < i { i - 1 } else { i } } None => i };
                l.insert(i.min(l.len()), (p.cle, pris));
            }
            Some(Cible::Groupe(t)) if !pris.is_empty() => {
                if let Some(q) = pos { l.remove(q); }
                let Some(x) = l.iter_mut().find(|x| x.0 == t) else { return true };
                let g = match t.strip_prefix("g:") { Some(g) => g.to_string(), None => { let e: Vec<&Epingle> = x.1.iter().chain(&pris).collect(); let n = self.nom_neuf(&e); n } };
                x.1.extend(pris);
                for e in &mut x.1 { e.groupe = g.clone(); }
            }
            _ => { self.redessine_tout(); return true; }
        }
        self.range(l.into_iter().map(|x| x.1).collect());
        true
    }
    unsafe fn dessine_groupe(&mut self, m: &[Appli], ics: &HashMap<String, Option<Paire>>, r: R, a: f32) {
        self.g.rr(r, r.w * 0.28, bl(0.13));
        let (e, t) = (r.w * 0.075, r.w * 0.40);
        for (i, x) in m.iter().take(4).enumerate() {
            let c = R::new(r.x + e + (i % 2) as f32 * (t + e * 0.67), r.y + e + (i / 2) as f32 * (t + e * 0.67), t, t);
            let act = !x.fens.is_empty() || self.tourne.contains(&x.cle);
            self.icone(ics.get(&x.cle).cloned().flatten(), &x.cle, &x.nom, c, act, if act { a } else { a * 0.7 });
        }
    }
    unsafe fn m_groupe(&mut self, r: R, p: (f32, f32), g: &str) {
        let m = self.membres(g);
        let px = (32.0 * self.menu.ech).round() as i32;
        self.g.txt(g, R::new(r.x + 18.0, r.y + 8.0, r.w - 36.0, 24.0), 12.5, 600, Al::G, bl(0.75));
        let co = colonnes(m.len());
        // ce qui se passe dans le groupe, sous les icônes
        let l = self.menu.acts.clone();
        self.menu.vif = l.iter().any(|x| crate::activites::vif(&x.1));
        let mut y = r.y + 34.0 + m.len().div_ceil(co.max(1)) as f32 * 78.0 + 4.0;
        for (a, x) in &l {
            let c = R::new(r.x + 12.0, y, r.w - 24.0, crate::activites::haut(x));
            self.menu.zones.push((c, Action::Clic(Zone::Epinglee(a.cle.clone()))));
            self.carte_activite(c, p, a, x);
            y += c.h + 6.0;
        }
        let r = R::new(r.x + (r.w - 20.0 - co as f32 * 84.0) / 2.0, r.y, r.w, r.h);
        for (i, a) in m.iter().enumerate() {
            let c = R::new(r.x + 10.0 + (i % co) as f32 * 84.0, r.y + 34.0 + (i / co) as f32 * 78.0, 84.0, 76.0);
            let s = c.has(p.0, p.1);
            let act = s || !a.fens.is_empty() || self.tourne.contains(&a.cle);
            if s { self.g.rr(c.inset(2.0), 12.0, bl(0.11)); }
            let ic = self.ic.prend(a, px);
            self.icone(ic, &format!("d{}", a.cle), &a.nom, R::new(c.cx() - 16.0, c.y + 11.0, 32.0, 32.0), act, if act { 1.0 } else { 0.75 });
            self.g.txt(&a.nom, R::new(c.x + 5.0, c.y + 49.0, c.w - 10.0, 18.0), 11.0, 500, Al::C, bl(if s { 1.0 } else { 0.8 }));
            self.menu.zones.push((c, Action::Clic(Zone::Epinglee(a.cle.clone()))));
            // appli en cours : une croix pour la quitter, visible quand on passe dessus
            if s && self.vivante(a) {
                let b = R::new(c.right() - 28.0, c.y, 28.0, 28.0);
                let sb = b.has(p.0, p.1);
                let (x, y, d, co) = (b.cx(), b.cy(), 3.2, gris(0.05, 1.0));
                self.g.rond(x, y, if sb { 10.0 } else { 9.0 }, bl(if sb { 1.0 } else { 0.72 }));
                self.g.trait_((x - d, y - d), (x + d, y + d), co, 1.5);
                self.g.trait_((x - d, y + d), (x + d, y - d), co, 1.5);
                self.menu.zones.push((b, Action::Quitte(a.cle.clone())));
            }
        }
    }

    /// Essais : données factices, et images de chaque élément écrites sur le disque.
    pub unsafe fn menu_demo(&mut self, z: Zone, f: &str) {
        self.ouvre_menu(0, z);
        self.dessine_menu(true);
        ecrit_image(self.menu.s.as_mut().unwrap(), f);
        self.ferme_menu();
    }
    pub unsafe fn demo(&mut self, dossier: &str) {
        for i in 0..self.barres.len() {
            self.barres[i].visible = true;
            self.barres[i].bande.impose(None);
            self.barres[i].empreinte = 0;
            self.dessine_barre(i);
            ecrit_image(self.barres[i].s.as_mut().unwrap(), &format!("{dossier}/barre{i}.bgra"));
            self.barres[i].bande.impose(Some((31, 31, 31)));
            self.barres[i].empreinte = 0;
            self.dessine_barre(i);
            ecrit_image(self.barres[i].s.as_mut().unwrap(), &format!("{dossier}/barre_assortie{i}.bgra"));
            self.barres[i].bande.impose(None);
            self.barres[i].empreinte = 0;
        }
        let mut l = vec![Zone::Groupe("Jeux".into()), Zone::Demarrer, Zone::Recherche, Zone::Ajouter, Zone::Perf, Zone::Ia, Zone::Musique, Zone::Presse, Zone::Heure, Zone::Son, Zone::Reseau, Zone::Batterie, Zone::Cachees, Zone::Reglages];
        if let Some(a) = self.ouv.first() { l.push(Zone::Ouverte(a.cle.clone())); }
        {
            use sansfil::{Appareil as A, Genre::*, Reseau as N};
            let mut e = self.sf.lock().unwrap();
            e.appareils = vec![A::essai("WH-1000XM5", Casque, true, Some(80), true), A::essai("MX Master 3S", Souris, true, Some(55), false), A::essai("Enceinte JBL Flip", Casque, false, None, true), A::essai("Manette sans fil Xbox", Manette, false, None, false), A::essai("Clavier Keychron", Clavier, false, None, false), A::essai("iPhone", Telephone, false, None, false)];
            e.proches = vec![("x".into(), "Galaxy Buds".into())];
            e.reseaux = vec![N::essai("Réseau maison", 92, true, true, true), N::essai("Livebox-4F20", 71, true, false, false), N::essai("eduroam", 48, true, false, true), N::essai("Café gratuit", 30, false, false, false), N::essai("Freebox-A1", 12, true, false, false)];
        }
        for z in l {
            let n = format!("{z:?}").split('(').next().unwrap().to_lowercase();
            self.survol = Some((0, z.clone(), Instant::now()));
            if let Some(r) = self.barres[0].zones.iter().find(|x| x.1 == z) { self.souris = (self.barres[0].x + (r.0.cx() * self.barres[0].ech) as i32, self.barres[0].y + ((r.0.cy() - 8.0) * self.barres[0].ech) as i32); }
            self.barres[0].empreinte = 0;
            self.dessine_barre(0);
            ecrit_image(self.barres[0].s.as_mut().unwrap(), &format!("{dossier}/barre_{n}.bgra"));
            self.ouvre_menu(0, z);
            let _ = GdiFlush();
            if n == "musique" {
                let d = Instant::now();
                for _ in 0..60 { self.dessine_menu(true); }
                println!("menu musique : {:.2} ms par image", d.elapsed().as_secs_f64() * 1000.0 / 60.0);
            }
            println!("{n} x={} y={}", self.menu.x, self.menu.y);
            ecrit_image(self.menu.s.as_mut().unwrap(), &format!("{dossier}/menu_{n}.bgra"));
            self.ferme_menu();
        }
        self.activites_demo(dossier);
        self.volet = 0;
        self.menu.zone = Some(Zone::Reseau);
        for (v, n) in [(1u8, "wifi"), (2, "bt"), (1, "mdp")] {
            self.volet = v;
            if n == "mdp" { self.mdp = self.sf.lock().unwrap().reseaux.get(1).cloned().map(|r| (r, "azertyuiop".into())); }
            self.souris = (self.menu.x + (200.0 * self.menu.ech) as i32, self.menu.y + (180.0 * self.menu.ech) as i32);
            self.dessine_menu(true);
            ecrit_image(self.menu.s.as_mut().unwrap(), &format!("{dossier}/menu_{n}.bgra"));
        }
        self.mdp_vu = true;
        self.dessine_menu(true);
        ecrit_image(self.menu.s.as_mut().unwrap(), &format!("{dossier}/menu_mdpvu.bgra"));
        self.ferme_menu();
        self.survol = None;
        self.ile_demo(dossier);
    }
}
pub fn ecrit_image(s: &mut Surface, f: &str) {
    let mut b = vec![];
    b.extend((s.w as u32).to_le_bytes()); b.extend((s.h as u32).to_le_bytes());
    b.extend_from_slice(s.pixels());
    let _ = std::fs::write(f, b);
}
fn abrege(m: u16) -> &'static str { ["janv.", "févr.", "mars", "avril", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."][(m.clamp(1, 12) - 1) as usize] }
fn poids(o: u64) -> String { let mo = o as f64 / 1048576.0; if mo >= 1000.0 { format!("{} Go", virg(mo / 1024.0, 1)) } else { format!("{mo:.0} Mo") } }
fn colonnes(n: usize) -> usize { if n <= 4 { n } else if n <= 12 { 4 } else { 6 } }
fn haut_ia(u: &ia::Usage) -> f32 { (if u.fenetres.is_empty() { 60.0 } else { 178.0 }) + if u.tokens.is_some() { 24.0 } else { 0.0 } }
/// « 5 heures » devient « 5 h » dans la barre.
fn abrege_limite(n: &str) -> String {
    let mut m = n.split_whitespace();
    match (m.next(), m.next()) { (Some(a), Some(b)) if a.parse::<u32>().is_ok() => format!("{a} {}", b.chars().next().unwrap_or(' ')), _ => n.chars().take(5).collect() }
}

// ---- petits dessins ----
/// Réglage à glisser : trait fin, qui s'épaissit et montre sa poignée quand on le vise.
pub unsafe fn glissiere(g: &Gfx, r: R, v: f32, vise: bool, actif: bool) {
    let e = if vise { 7.0 } else { 5.0 };
    let b = R::new(r.x, r.cy() - e / 2.0, r.w, e);
    let x = b.x + b.w * v.clamp(0.0, 1.0);
    g.rr(b, e / 2.0, bl(0.16));
    if v > 0.0 { g.rr(R::new(b.x, b.y, (x - b.x).max(e), e), e / 2.0, bl(if actif { 0.95 } else { 0.4 })); }
    if vise { g.rond(x, r.cy(), 9.5, gris(0.0, 0.35)); g.rond(x, r.cy(), 8.0, bl(1.0)); }
}
const LECTURE: &str = "Lecture…";
/// Activités montrées au plus sous les aperçus.
const ACTIVITES: usize = 3;
/// Case d'une fenêtre dans l'aperçu : plus il y en a, plus elles sont petites.
fn tuile(n: usize) -> (f32, f32) { if n <= 1 { (300.0, 200.0) } else if n <= 3 { (256.0, 175.0) } else { (220.0, 160.0) } }
unsafe fn jauge(g: &Gfx, r: R, v: f32) {
    g.rr(r, r.h / 2.0, bl(0.15));
    let w = r.w * (v / 100.0).clamp(0.0, 1.0);
    // au-delà de 90 %, la jauge s'épaissit : l'alerte se voit sans couleur
    if v >= 90.0 { let q = R::new(r.x, r.y - 1.0, w, r.h + 2.0); g.rr(q, q.h / 2.0, bl(1.0)); } else if v > 0.5 { g.rr(R::new(r.x, r.y, w.max(r.h), r.h), r.h / 2.0, bl(0.88)); }
}
/// Cercle de progression, du haut dans le sens des aiguilles. Il s'épaissit à partir de 90 %.
/// Œil ouvert : le mot de passe est visible. Barré : il est caché.
unsafe fn oeil(g: &Gfx, x: f32, y: f32, t: f32, c: windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F, ouvert: bool) {
    // deux arcs d'un même cercle, l'un au-dessus, l'autre au-dessous
    let (r, d) = (t * 0.56, t * 0.30);
    g.arc(x, y + d, r, 212.0, 328.0, c, 1.5);
    g.arc(x, y - d, r, 32.0, 148.0, c, 1.5);
    g.rond(x, y, t * 0.14, c);
    if !ouvert { g.trait_((x - t * 0.36, y + t * 0.36), (x + t * 0.36, y - t * 0.36), c, 1.5); }
}
unsafe fn chevron(g: &Gfx, x: f32, y: f32, c: windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F) { let d = 3.4; g.poly(&[(x - d * 0.5, y - d), (x + d * 0.6, y), (x - d * 0.5, y + d)], false, c, 1.5); }
/// Force du signal : point et trois arcs, éteints au-delà de la force reçue.
unsafe fn ondes_wifi(g: &Gfx, x: f32, y: f32, t: f32, c: windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F, signal: u32) {
    g.rond(x, y - 1.0, 1.7, c);
    for k in 0..3u32 { let mut c = c; if signal < [20, 45, 70][k as usize] { c.a *= 0.28; } g.arc(x, y - 1.0, t * (0.28 + k as f32 * 0.24), 225.0, 315.0, c, 1.8); }
}
unsafe fn appareil(g: &Gfx, k: sansfil::Genre, x: f32, y: f32, t: f32, c: windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F) {
    use sansfil::Genre::*;
    let e = t * 0.10;
    match k {
        Casque => { g.arc(x, y + t * 0.02, t * 0.36, 180.0, 360.0, c, e); for s in [-1.0, 1.0] { g.rr(R::new(x + s * t * 0.36 - t * 0.10, y + t * 0.02, t * 0.20, t * 0.34), t * 0.08, c); } }
        Clavier => { g.bord(R::new(x - t * 0.44, y - t * 0.26, t * 0.88, t * 0.52), t * 0.10, c, e); for i in 0..4 { g.rond(x + t * (i as f32 - 1.5) * 0.17, y - t * 0.07, t * 0.045, c); } g.trait_((x - t * 0.18, y + t * 0.11), (x + t * 0.18, y + t * 0.11), c, e * 0.9); }
        Souris => { g.bord(R::new(x - t * 0.24, y - t * 0.40, t * 0.48, t * 0.80), t * 0.24, c, e); g.trait_((x, y - t * 0.22), (x, y - t * 0.08), c, e); }
        Manette => { g.rr(R::new(x - t * 0.46, y - t * 0.24, t * 0.92, t * 0.50), t * 0.24, c); let mut n = c; let v = if c.r > 0.5 { 0.0 } else { 1.0 }; n.r = v; n.g = v; n.b = v; n.a = 0.85; g.trait_((x - t * 0.32, y), (x - t * 0.12, y), n, e * 0.9); g.trait_((x - t * 0.22, y - t * 0.10), (x - t * 0.22, y + t * 0.10), n, e * 0.9); g.rond(x + t * 0.16, y + t * 0.05, t * 0.055, n); g.rond(x + t * 0.30, y - t * 0.05, t * 0.055, n); }
        Telephone => { g.bord(R::new(x - t * 0.24, y - t * 0.43, t * 0.48, t * 0.86), t * 0.10, c, e); g.trait_((x - t * 0.06, y + t * 0.29), (x + t * 0.06, y + t * 0.29), c, e); }
        Ordi => { g.bord(R::new(x - t * 0.36, y - t * 0.32, t * 0.72, t * 0.48), t * 0.07, c, e); g.trait_((x - t * 0.46, y + t * 0.30), (x + t * 0.46, y + t * 0.30), c, e); }
        Autre => { let (a, b) = (t * 0.20, t * 0.38); g.poly(&[(x - a, y - a), (x + a, y + a), (x, y + b), (x, y - b), (x + a, y - a), (x - a, y + a)], false, c, e * 0.9); }
    }
}
pub unsafe fn anneau(g: &Gfx, x: f32, y: f32, ray: f32, ep: f32, v: Option<f32>) {
    g.cercle(x, y, ray, bl(0.16), ep);
    let p = v.unwrap_or(0.0).clamp(0.0, 100.0);
    let e = if p >= 90.0 { ep * 1.35 } else { ep };
    if p >= 99.9 { g.cercle(x, y, ray, bl(1.0), e); } else if p >= 0.5 { g.arc(x, y, ray, -90.0, -90.0 + 3.6 * p, bl(0.96), e); }
}
unsafe fn logo(g: &Gfx, x: f32, y: f32, t: f32, s: bool) {
    let (c, e) = (t * 0.46, t * 0.08);
    for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        g.rr(R::new(x - t / 2.0 + i as f32 * (c + e), y - t / 2.0 + j as f32 * (c + e), c, c), t * 0.10, bl(if s { 1.0 } else { 0.92 }));
    }
}
unsafe fn loupe(g: &Gfx, x: f32, y: f32, t: f32, s: bool) {
    let c = bl(if s { 1.0 } else { 0.9 });
    g.cercle(x - t * 0.09, y - t * 0.09, t * 0.36, c, t * 0.115);
    g.trait_((x + t * 0.19, y + t * 0.19), (x + t * 0.44, y + t * 0.44), c, t * 0.125);
}
pub unsafe fn presse_papiers(g: &Gfx, x: f32, y: f32, t: f32, c: windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F) {
    g.bord(R::new(x - t * 0.36, y - t * 0.38, t * 0.72, t * 0.84), t * 0.13, c, t * 0.095);
    g.rr(R::new(x - t * 0.19, y - t * 0.50, t * 0.38, t * 0.22), t * 0.07, c);
    for (k, l) in [(0.02, 0.18), (0.22, 0.10)] { g.trait_((x - t * 0.18, y + t * k), (x + t * l, y + t * k), c, t * 0.085); }
}
pub unsafe fn note(g: &Gfx, x: f32, y: f32, t: f32, c: windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F, joue: bool) {
    let l = if joue { [0.45, 0.95, 0.65, 0.35] } else { [0.18; 4] };
    for (i, h) in l.iter().enumerate() { let px = x + (i as f32 - 1.5) * t * 0.27; g.trait_((px, y - h * t / 2.0), (px, y + h * t / 2.0), c, t * 0.13); }
}
pub unsafe fn reseau(g: &Gfx, x: f32, y: f32, t: f32, c: windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F, r: Reseau, force: Option<u8>) {
    let e = t * 0.095;
    if r == Reseau::Cable {
        g.bord(R::new(x - t * 0.45, y - t * 0.40, t * 0.90, t * 0.58), t * 0.10, c, e);
        g.trait_((x, y + t * 0.18), (x, y + t * 0.38), c, e);
        g.trait_((x - t * 0.22, y + t * 0.40), (x + t * 0.22, y + t * 0.40), c, e);
        return;
    }
    let by = y + t * 0.32;
    g.rond(x, by, t * 0.08, c);
    let mut d = c;
    if r == Reseau::Aucun { d.a *= 0.35; }
    // les arcs au-delà de la force reçue restent en retrait
    for (i, k) in [0.27, 0.50, 0.73].into_iter().enumerate() { let mut q = d; if r == Reseau::Wifi && force.map(|f| i as u8 >= f).unwrap_or(false) { q.a *= 0.28; } g.arc(x, by, t * k, -136.0, -44.0, q, e); }
    if r == Reseau::Aucun { g.trait_((x - t * 0.38, y - t * 0.38), (x + t * 0.38, y + t * 0.38), c, e); }
}
pub unsafe fn batterie(g: &Gfx, x: f32, y: f32, t: f32, c: windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F, p: u8, charge: bool) {
    let r = R::new(x - t * 0.5, y - t * 0.27, t * 0.9, t * 0.54);
    g.bord(r, t * 0.14, c, t * 0.075);
    g.rr(R::new(r.right() + t * 0.05, y - t * 0.10, t * 0.075, t * 0.20), t * 0.03, c);
    let i = r.inset(t * 0.11);
    g.rr(R::new(i.x, i.y, (i.w * p as f32 / 100.0).max(t * 0.08), i.h), t * 0.05, c);
    // en charge : un petit repère au-dessus, lisible même batterie pleine
    if charge { let (a, b) = (r.cx(), r.y - t * 0.16); g.poly(&[(a - t * 0.13, b), (a + t * 0.13, b), (a, b - t * 0.17)], true, c, 0.0); }
}
pub unsafe fn haut_parleur(g: &Gfx, x: f32, y: f32, t: f32, c: windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F, s: Option<(f32, bool)>) {
    let x0 = x - t * 0.48;
    g.poly(&[(x0, y - t * 0.15), (x0 + t * 0.20, y - t * 0.15), (x0 + t * 0.46, y - t * 0.38), (x0 + t * 0.46, y + t * 0.38), (x0 + t * 0.20, y + t * 0.15), (x0, y + t * 0.15)], true, c, 0.0);
    let (v, m) = s.unwrap_or((0.0, true));
    let ox = x0 + t * 0.48;
    if m || v <= 0.0 { let (a, d) = (ox + t * 0.32, t * 0.14); g.trait_((a - d, y - d), (a + d, y + d), c, t * 0.095); g.trait_((a - d, y + d), (a + d, y - d), c, t * 0.095); return; }
    g.arc(ox, y, t * 0.24, -48.0, 48.0, c, t * 0.095);
    if v > 0.45 { g.arc(ox, y, t * 0.46, -48.0, 48.0, c, t * 0.095); }
}
