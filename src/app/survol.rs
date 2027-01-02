//! La souris et le clavier sur la barre : survol, délais, curseurs qu'on glisse, icônes qu'on déplace.
use super::*;
use crate::socle::fichiers::journal;
use crate::systeme::{crochet, fenetres::*, nos_fenetres::*, processus::clic_gauche};
use crate::applis::{cle_groupe, deplace, epingle_de};
use crate::releves::rapides;
use crate::dessin::controles::part;
use crate::barre::{Prise, Zone};
use crate::menus::{self, Action};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::core::w;

pub struct Survol {
    /// Élément visé, sa barre, et depuis quand.
    pub sur: Option<(usize, Zone, Instant)>,
    /// La souris a quitté la barre et le menu.
    pub sortie: Option<Instant>,
    /// Élément sur lequel on vient de cliquer : son menu ne se rouvre pas tant que la souris n'en est pas sortie.
    pub tait: Option<(usize, Zone)>,
    /// Curseur à l'écran, et dernier mouvement traité.
    pub souris: (i32, i32), vu: Instant,
    /// La minuterie de survol tourne.
    pub suivi: bool,
    /// Barre parcourue au clavier : rang de l'élément choisi.
    clavier: Option<usize>,
    /// Menu d'une appli cachée ouvert par-dessus le nôtre : son processus, et depuis quand.
    pub gele: Option<(u32, Instant)>,
    pub prise: Option<Prise>,
}
impl Default for Survol {
    fn default() -> Survol {
        Survol { sur: None, sortie: None, tait: None, souris: (i32::MIN, 0), vu: Instant::now(), suivi: false, clavier: None, gele: None, prise: None }
    }
}
impl Survol { fn vise(&self) -> Option<(usize, Zone)> { self.sur.as_ref().map(|s| (s.0, s.1.clone())) } }
/// Menus qui s'ouvrent d'un clic, jamais au survol.
fn au_clic(z: &Zone) -> bool { matches!(z, Zone::Demarrer | Zone::Recherche | Zone::Ajouter) }
/// L'un des boutons de la souris a servi depuis la dernière lecture.
unsafe fn boutons() -> bool { [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().fold(false, |o, v| o | (GetAsyncKeyState(v.0 as i32) as u16 & 0x8001 != 0)) }

impl Ui {
    pub fn zone_ecran(&self, p: POINT) -> Option<(usize, Zone)> {
        self.barres.iter().enumerate().find_map(|(i, b)| b.zone_a(p).map(|z| (i, z)))
    }
    pub unsafe fn zone_souris(&self) -> Option<(usize, Zone)> { self.zone_ecran(souris()) }

    // ---- survol ----
    pub unsafe fn souris_bouge(&mut self, h: HWND) { if !self.survol.suivi { self.survol.suivi = true; SetTimer(Some(h), T_SURVOL, 16, None); } }
    /// Mouvement signalé par Windows : la surbrillance suit sans attendre le prochain battement.
    pub unsafe fn suit_souris(&mut self, h: HWND) {
        // une souris de jeu envoie jusqu'à 1000 positions par seconde : une sur sept suffit
        if self.survol.vu.elapsed().as_millis() < 7 { return; }
        self.survol.vu = Instant::now();
        let p = souris();
        // Windows en signale parfois un sans que la souris ait bougé
        if self.survol.clavier.is_some() { if (p.x, p.y) == self.survol.souris { return; } self.fin_clavier(); }
        self.tic_survol(h);
    }
    /// Appelé à chaque image tant que la souris est sur la barre ou qu'un menu est ouvert.
    pub unsafe fn tic_survol(&mut self, h: HWND) {
        // au clavier, la souris immobile ne décide de rien ; un clic, si
        if self.survol.clavier.is_some() { if boutons() { self.fin_clavier(); } return; }
        let p = souris();
        let bouge = (p.x, p.y) != self.survol.souris;
        self.survol.souris = (p.x, p.y);
        if self.glisse_en_cours() || self.deplace_en_cours(p) { return; }
        let etat = |u: &Ui| (u.survol.vise(), u.menu.zone().cloned(), u.menu.barre);
        let avant = etat(self);
        let z = self.zone_ecran(p);
        if z != self.survol.vise() { self.survol.sur = z.map(|(n, z)| (n, z, Instant::now())); }
        if self.survol.tait.is_some() && self.survol.tait != self.survol.vise() { self.survol.tait = None; }
        self.ouvre_ou_ferme(p);
        // la barre ne change que si l'élément survolé ou le menu change ; le reste passe par `rafraichit`
        if avant != etat(self) { self.dessine_barres(); }
        if self.menu.ouvert.is_some() { if bouge { self.dessine_menu(false); } return; }
        if self.survol.sur.is_some() { return; }
        self.survol.suivi = false;
        self.survol.souris.0 = i32::MIN;
        let _ = KillTimer(Some(h), T_SURVOL);
        self.dessine_barres();
    }
    /// Le menu suit l'élément survolé, après un court délai, et se ferme un peu après le départ de la souris.
    unsafe fn ouvre_ou_ferme(&mut self, p: POINT) {
        let (ouvert, fige) = (self.menu.ouvert.is_some(), self.menu.fige());
        let Some((n, z, t)) = self.survol.sur.clone() else {
            if self.menu.dedans(p) || self.menu_appli_ouvert() { self.survol.sortie = None; }
            else if ouvert && !fige && self.survol.sortie.get_or_insert_with(Instant::now).elapsed().as_millis() > 260 { self.ferme_menu(); }
            return;
        };
        let veut = !au_clic(&z) && self.survol.tait.is_none() && !fige;
        let courant = self.menu.est(&z) && self.menu.barre == n;
        // menu déjà ouvert à côté : on passe de l'un à l'autre plus vite
        let delai = if ouvert { self.cfg.delai_menu_ms.min(90) } else { self.cfg.delai_menu_ms };
        if veut && !courant && (delai as u128..100_000).contains(&t.elapsed().as_millis()) { self.ouvre_menu(n, z); }
        if courant || veut || fige { self.survol.sortie = None; } else if self.menu.ouvert.is_some() { self.survol.sortie.get_or_insert_with(Instant::now); }
    }
    /// Filet de sécurité : la souris est sur la barre, mais Windows ne l'a pas signalé.
    pub unsafe fn rattrape_survol(&mut self) {
        if self.survol.suivi { return; }
        let p = souris();
        let Some((n, _)) = self.zone_ecran(p) else { return };
        let h = WindowFromPoint(p);
        if !self.est_a_nous(h) {
            journal(&format!("souris captée au-dessus de la barre par « {} »", classe(h)));
            au_dessus(self.barres[n].hwnd, SET_WINDOW_POS_FLAGS(0));
        }
        self.souris_bouge(self.barres[n].hwnd);
    }
    /// Clic droit sur une appli cachée : son menu s'ouvre, le nôtre reste affiché derrière.
    unsafe fn menu_appli_ouvert(&mut self) -> bool {
        let Some((pid, t)) = self.survol.gele else { return false };
        let s = t.elapsed().as_millis();
        if s < 900 { return true; }
        // menu classique de Windows, ou fenêtre visible dessinée par l'appli elle-même
        let classique = FindWindowW(w!("#32768"), None).is_ok_and(|h| IsWindowVisible(h).as_bool());
        let f = GetForegroundWindow();
        let (mut p, mut r) = (0, RECT::default());
        GetWindowThreadProcessId(f, Some(&mut p));
        let _ = GetWindowRect(f, &mut r);
        let maison = p == pid && IsWindowVisible(f).as_bool() && r.right - r.left > 20 && r.bottom - r.top > 20;
        if s < 60_000 && (classique || maison) { return true; }
        self.survol.gele = None;
        false
    }

    // ---- clavier ----
    fn parcourt(&mut self, i: Option<usize>) { self.survol.clavier = i; crochet::parcours(i.is_some()); }
    pub unsafe fn fin_clavier(&mut self) {
        if self.survol.clavier.is_none() { return; }
        self.parcourt(None);
        self.survol.sur = None;
        self.ferme_menu();
        self.dessine_barres();
    }
    /// Win+T puis flèches : 0 entrée, 1 précédent, 2 suivant, 3 valider, 4 sortir. Rend l'élément à activer.
    pub unsafe fn au_clavier(&mut self, k: usize) -> Option<Zone> {
        let n = self.barres.iter().position(|b| b.visible)?;
        let l: Vec<Zone> = self.barres[n].zones.0.iter().map(|z| z.1.clone()).collect();
        let nb = l.len();
        if nb == 0 || k == 4 || (k > 0 && self.survol.clavier.is_none()) { self.fin_clavier(); return None; }
        let i = match (k, self.survol.clavier) {
            (0, None) => l.iter().position(|z| matches!(z, Zone::Epinglee(_) | Zone::Groupe(_) | Zone::Ouverte(_))).unwrap_or(0),
            (1, Some(i)) => (i + nb - 1) % nb,
            (3, Some(i)) => i.min(nb - 1),
            (_, i) => (i.unwrap_or(0) + 1) % nb,
        };
        let z = l[i].clone();
        if k == 3 { self.fin_clavier(); return Some(z); }
        // vide l'état des boutons : seul un clic à venir compte
        if self.survol.clavier.is_none() { boutons(); let p = souris(); self.survol.souris = (p.x, p.y); }
        self.parcourt(Some(i));
        self.souris_bouge(self.barres[n].hwnd);
        self.survol.sur = Some((n, z.clone(), Instant::now()));
        if au_clic(&z) { self.ferme_menu(); } else { self.ouvre_menu(n, z); }
        self.dessine_barres();
        None
    }

    // ---- curseurs d'un menu ----
    pub unsafe fn commence_glisse(&mut self, a: Action) {
        SetCapture(self.menu.hwnd);
        self.menu.traine = Some(a.clone());
        self.glisse(&a);
    }
    /// Vrai tant que le bouton reste enfoncé sur un curseur.
    unsafe fn glisse_en_cours(&mut self) -> bool {
        let Some(a) = self.menu.traine.clone() else { return false };
        if GetAsyncKeyState(clic_gauche()) < 0 { self.glisse(&a); return true; }
        self.menu.traine = None;
        let _ = ReleaseCapture();
        match a {
            // tout est déjà changé en mémoire : on l'écrit, et on l'applique partout
            Action::Regle(_) | Action::Repos(_) => self.change(|_| {}),
            Action::Position => if let Some(v) = self.part_glisse(&a) { self.releves.avance(v); },
            _ => {}
        }
        false
    }
    fn part_glisse(&self, a: &Action) -> Option<f32> { Some(part(self.menu.zones.place(a)?, self.menu.ici(self.survol.souris).0)) }
    unsafe fn glisse(&mut self, a: &Action) {
        let p = souris();
        self.survol.souris = (p.x, p.y);
        let v = self.part_glisse(a);
        match (a, v) {
            // redessine aussi le menu
            (Action::Volume, Some(v)) => { self.volume(v); return; }
            (Action::Luminosite, Some(v)) => {
                let n = (v * 100.0).round().max(1.0) as u8;
                let avant = self.releves.rapides.lock().unwrap().luminosite.replace(n);
                if avant != Some(n) { let _ = self.releves.ordres_rapides.send(rapides::Ordre::Luminosite(n)); }
            }
            (Action::VolumeDe(c), Some(v)) => activites::regle(c.clone(), activites::Reglage::Volume(v)),
            (Action::Repos(menus::Choix::Curseur(i)), Some(v)) => menus::repos::regle(&mut self.cfg, *i, v),
            (Action::Regle(i), Some(v)) => { menus::reglages::regle(&mut self.cfg, *i, v); if *i == menus::reglages::OPACITE { self.redessine_tout(); } }
            _ => {}
        }
        self.dessine_menu(true);
    }
    pub unsafe fn molette(&mut self, d: i32, sur: Option<Zone>) {
        // le volume d'abord, quand la souris est sur son icône ; un menu où l'on tape garde la molette pour lui
        let z = sur.or_else(|| self.menu.zone().cloned());
        if !self.menu.fige() && matches!(z, Some(Zone::Son | Zone::Musique)) {
            let v = self.releves.son.map(|s| s.0).unwrap_or(0.0);
            self.volume((v * 50.0).round() / 50.0 + d.signum() as f32 * 0.02);
        }
        else if z.as_ref() == self.menu.zone() || self.menu.fige() { if self.menu.contenu().is_some_and(|c| c.molette(d)) { self.dessine_menu(true); } }
    }

    // ---- icônes déplacées ----
    /// Bouton enfoncé sur une icône : ce sera un clic, ou un déplacement si la souris bouge.
    pub unsafe fn prend(&mut self, p: POINT) -> bool {
        let Some((barre, z)) = self.zone_ecran(p) else { return false };
        let cle = match z { Zone::Epinglee(c) | Zone::Ouverte(c) => c, Zone::Groupe(g) => cle_groupe(&g), _ => return false };
        self.survol.prise = Some(Prise { barre, cle, x0: p.x, actif: false });
        true
    }
    /// Vrai si une icône suit la souris.
    unsafe fn deplace_en_cours(&mut self, p: POINT) -> bool {
        let Some(pr) = &mut self.survol.prise else { return false };
        if !pr.actif {
            if GetAsyncKeyState(clic_gauche()) >= 0 { self.survol.prise = None; return false; }
            let e = self.barres.get(pr.barre).map(|b| b.ech).unwrap_or(1.0);
            if (p.x - pr.x0).abs() as f32 <= 7.0 * e { return false; }
            pr.actif = true;
            self.ferme_menu();
        }
        self.survol.sur = None;
        self.dessine_barres();
        true
    }
    /// Bouton relâché. Vrai si c'était un déplacement, et non un clic.
    pub unsafe fn lache(&mut self) -> bool {
        let Some(p) = self.survol.prise.take().filter(|p| p.actif) else { return false };
        self.survol.tait = self.zone_souris();
        let cible = self.barres.get(p.barre).and_then(|b| b.cible(&p, self.survol.souris));
        let neuve = self.applis.ouv.iter().find(|a| a.cle == p.cle).and_then(epingle_de);
        let l = cible.and_then(|c| deplace(self.cfg.epingles.as_deref().unwrap_or_default(), &p.cle, neuve, c));
        match l { Some(l) => self.change(|c| c.epingles = Some(l)), None => self.redessine_tout() }
        true
    }
}
