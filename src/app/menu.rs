//! La fenêtre des menus : l'ouvrir, la fermer, la dessiner et l'animer. Ce qu'elle contient vit dans `menus/`.
use super::*;
use crate::systeme::{animation::*, nos_fenetres::*};
use crate::releves::{rapides, sansfil};
use crate::dessin::{controles::*, gfx::*};
use crate::barre::Zone;
use crate::menus::{Action, Frappe, HAUT, Lanceur, Page};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Durée de l'entrée : un glissement vers le haut avec un fondu.
const ENTREE: f32 = 0.17;
/// Période de l'animation : pendant l'entrée, puis pour un contenu qui bouge, puis pour la musique au repos.
const VITE: u32 = 16;
const VIF: u32 = 80;
const LENT: u32 = 200;

impl Ui {
    // ---- ouvrir et fermer ----
    pub unsafe fn ouvre_menu(&mut self, n: usize, z: Zone) {
        if let Zone::Epinglee(c) | Zone::Ouverte(c) = &z {
            // appli fermée : rien à montrer
            if !self.applis.appli(c).is_some_and(|a| self.applis.vivante(a)) { self.ferme_menu(); return; }
        }
        let premier = !self.quitte_contenu();
        let Some(b) = self.barres.get(n) else { return };
        let m = &mut self.menu;
        // la page de veille est haute : sur un petit écran, elle rétrécit
        let tient = (b.y - b.rc.top) as f32 / (crate::menus::repos::taille().1 + 2.0 * OMBRE);
        (m.barre, m.ech, m.vise) = (n, if z == Zone::Repos { b.ech.min(tient) } else { b.ech }, 0);
        if premier { m.entree = Some(Instant::now()); }
        m.ouvert = Some(crate::menus::Ouvert { contenu: Contenu::neuf(&z, b.haut_libre()), zone: z });
        self.survol.sortie = None;
        self.accorde_releves();
        match self.menu.zone() {
            Some(Zone::Perf) => perf::reveille(),
            Some(Zone::Reseau) => { let _ = self.releves.ordres_rapides.send(rapides::Ordre::Lit); self.releves.bt(sansfil::OrdreBt::Lit); }
            _ => {}
        }
        self.dessine_menu(true);
        let _ = ShowWindow(self.menu.hwnd, SW_SHOWNOACTIVATE);
        au_dessus(self.menu.hwnd, SET_WINDOW_POS_FLAGS(0));
        self.pose_miniatures();
        self.cadence(VITE);
        // la souris est suivie dès l'ouverture : un curseur lâché sans rebouger doit s'enregistrer
        self.souris_bouge(self.barres[n].hwnd);
    }
    /// Seule sortie d'un contenu : ce qu'il retenait (frappe, ménage, mot de passe, défilement) disparaît avec lui.
    unsafe fn quitte_contenu(&mut self) -> bool {
        let Some(o) = self.menu.ouvert.take() else { return false };
        if o.zone == Zone::Recherche { self.menu.oubli = Some(Instant::now()); }
        self.survol.gele = None;
        true
    }
    pub unsafe fn ferme_menu(&mut self) {
        if !self.quitte_contenu() { return; }
        self.accorde_releves();
        let m = &mut self.menu;
        m.miniatures.retire(m.vign);
        let _ = ShowWindow(m.hwnd, SW_HIDE);
        let _ = KillTimer(Some(m.hwnd), T_ANIME);
        m.s = None; // rend la mémoire
        m.traine = None;
        m.anime = false;
        self.survol.sortie = None;
    }
    /// Ouvre ou ferme un menu où l'on tape. Sans souris dessus (touche Windows), sur l'écran du curseur.
    pub unsafe fn bascule_recherche(&mut self, z: Zone) {
        if self.menu.est(&z) { self.ferme_menu(); return; }
        let Some(n) = self.barre_du_curseur() else { return };
        let h = self.menu.hwnd.0 as isize;
        let trouve = move || unsafe { let _ = PostMessageW(Some(hw(h)), WM_TROUVE, WPARAM(0), LPARAM(0)); };
        if z == Zone::Recherche { recherche::releve(&self.releves.index, trouve); }
        let (c, rec) = (self.releves.catalogue.clone(), self.releves.recents.clone());
        let ep = (z == Zone::Demarrer).then(|| self.cfg.epingles.clone().unwrap_or_default());
        // relu à chaque ouverture : une appli installée entre-temps apparaît
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let l = crate::applis::catalogue();
            if let Some(e) = ep { let r = recherche::lit_recents(&l, &e); *rec.lock().unwrap() = r; }
            *c.lock().unwrap() = l;
            trouve();
        });
        self.ouvre_menu(n, z);
        self.menu.oubli = None;
    }
    /// Page de réglages, au milieu de l'écran du curseur.
    pub unsafe fn ouvre_reglages(&mut self) {
        let Some(n) = self.barre_du_curseur() else { return };
        self.cfg.demarrage = installation::au_demarrage();
        self.ferme_menu();
        self.ouvre_menu(n, Zone::Reglages);
    }
    /// Une fenêtre a disparu : le menu se ferme s'il n'a plus rien à montrer.
    pub unsafe fn suit_fenetres(&mut self) {
        let Some(Contenu::Apercu(a)) = self.menu.ouvert.as_ref().map(|o| &o.contenu) else { return };
        if a.utile(&self.cx()) { self.dessine_menu(true); } else { self.ferme_menu(); }
    }
    /// Le catalogue ou les noms de fichiers ont avancé.
    pub unsafe fn trouvailles(&mut self) {
        self.lanceur(|l, cx| if l.page == Page::Recherche { l.cherche(cx); });
        self.redessine_menu();
    }

    // ---- animation ----
    unsafe fn cadence(&mut self, ms: u32) {
        let m = &mut self.menu;
        if m.anime && m.rythme == ms { return; }
        (m.anime, m.rythme) = (true, ms);
        SetTimer(Some(m.hwnd), T_ANIME, ms, None);
    }
    pub unsafe fn tic_anime(&mut self) {
        let Some(o) = &self.menu.ouvert else { return };
        let entree = self.menu.entree.is_some_and(|t| t.elapsed().as_millis() < 190);
        if let Contenu::Musique { .. } = o.contenu {
            self.dessine_menu(true);
            // rapide seulement quand quelque chose bouge vraiment
            let defile = matches!(self.menu.contenu(), Some(Contenu::Musique { defile: true }));
            self.cadence(if entree || defile { VITE } else { LENT });
        }
        else if o.contenu.vif() { self.dessine_menu(true); if !entree { self.cadence(VIF); } }
        else {
            self.pose_menu();
            if !entree { self.menu.anime = false; let _ = KillTimer(Some(self.menu.hwnd), T_ANIME); }
        }
    }
    /// Relevés arrivés, ou seconde passée.
    pub unsafe fn rafraichit_menu(&mut self) {
        let Some(o) = &mut self.menu.ouvert else { return };
        if let Contenu::Perf(p) = &mut o.contenu { if let Some(m) = &mut p.menage { m.recolte(); } }
        // la musique a déjà sa propre cadence
        if matches!(o.contenu, Contenu::Musique { .. }) || self.menu.traine.is_some() { return; }
        self.dessine_menu(true);
        let vif = self.menu.ouvert.as_ref().is_some_and(|o| o.contenu.vif());
        if vif && !self.menu.anime { self.cadence(VIF); }
    }

    // ---- dessin ----
    pub unsafe fn redessine_menu(&mut self) { self.dessine_menu(true); }
    /// Sans `force`, un mouvement de souris ne redessine que si l'élément visé change.
    pub unsafe fn dessine_menu(&mut self, force: bool) {
        let Ui { cfg, g, icones, applis, releves, barres, menu, survol, pose, .. } = self;
        if !force {
            let i = menu.zones.rang(menu.ici(survol.souris)) + 1;
            if i == menu.vise { return; }
            menu.vise = i;
        }
        let Some(o) = menu.ouvert.as_mut() else { return };
        let Some(b) = barres.get(menu.barre).or(barres.first()) else { return };
        let (ech, cx) = (menu.ech, Contexte { cfg, applis, icones, releves });
        if let Contenu::Reglages { differe } = &mut o.contenu { *differe = *pose != Pose::de(cx.cfg); }
        o.contenu.prepare(&cx);
        let (w, h) = o.contenu.taille(&cx);
        (menu.w, menu.h) = (w + 2.0 * OMBRE, h + 2.0 * OMBRE);
        let (pw, ph) = ((menu.w * ech).round() as i32, (menu.h * ech).round() as i32);
        let mut s = match menu.s.take() { Some(s) if (s.w, s.h) == (pw, ph) => s, _ => Surface::new(menu.hwnd, pw, ph) };
        // Démarrer s'ouvre au milieu de l'écran, comme la barre ; les autres au-dessus de leur icône
        let milieu = (b.rc.right - b.rc.left) as f32 / 2.0 / ech;
        let x = if matches!(
            o.zone, Zone::Demarrer | Zone::Recherche | Zone::Reglages | Zone::Repos
        ) { milieu } else { b.zones.place(&o.zone).map(|r| r.cx()).unwrap_or(0.0) };
        menu.x = (b.x + ((x - menu.w / 2.0) * ech) as i32).clamp(b.rc.left, (b.rc.right - pw).max(b.rc.left));
        menu.y = b.y - ph + (OMBRE * ech) as i32;
        // la recherche garde son champ au même endroit et s'allonge vers le bas
        if o.zone == Zone::Recherche { menu.y = b.rc.top + ((b.y - b.rc.top) as f32 * HAUT) as i32; }
        menu.zones.vide();
        g.debut(&s, ech);
        let r = R::new(OMBRE, OMBRE, w, h);
        g.verre(r, 18.0, (cx.cfg.opacite + 0.16).min(0.97));
        // une fois le menu à sa place : avant, la souris viserait l'ancienne
        let p = ((survol.souris.0 - menu.x) as f32 / ech, (survol.souris.1 - menu.y) as f32 / ech);
        let mut toile = Toile { g: &mut *g, zones: &mut menu.zones, p, ech, tire: menu.traine.as_ref() };
        o.contenu.dessine(&mut toile, &cx, r, menu.entree);
        g.fin(&mut s);
        menu.s = Some(s);
        self.pose_menu();
        self.pose_miniatures();
    }
    unsafe fn pose_menu(&self) {
        let m = &self.menu;
        let Some(s) = &m.s else { return };
        let e = m.entree.filter(|_| anime()).map(|t| sortie_cubique(t.elapsed().as_secs_f32() / ENTREE)).unwrap_or(1.0);
        s.montre(m.x, m.y + ((1.0 - e) * 12.0 * m.ech) as i32, (e * 255.0) as u8);
    }
    unsafe fn pose_miniatures(&mut self) {
        let m = &mut self.menu;
        let Some(o) = &m.ouvert else { return };
        m.miniatures.pose(m.vign, o.contenu.cadres(), (m.x, m.y), (m.w, m.h), m.ech);
    }

    // ---- clavier ----
    pub unsafe fn tape(&mut self, c: char) -> Option<Action> { self.frappe(|o, cx| o.tape(c, cx)) }
    pub unsafe fn touche_menu(&mut self, v: VIRTUAL_KEY) -> Option<Action> { self.frappe(|o, cx| o.touche(v, cx)) }
    /// Rend l'action à faire, s'il y en a une.
    unsafe fn frappe(&mut self, f: impl FnOnce(&mut Contenu, &Contexte) -> Frappe) -> Option<Action> {
        let Ui { cfg, icones, applis, releves, menu, .. } = self;
        match f(&mut menu.ouvert.as_mut()?.contenu, &Contexte { cfg, applis, icones, releves }) {
            Frappe::Rien => {}
            Frappe::Redessine => self.dessine_menu(true),
            Frappe::Ferme => self.ferme_menu(),
            Frappe::Fait(a) => return Some(a),
        }
        None
    }
    /// Agit sur le lanceur, s'il est ouvert.
    pub fn lanceur<T>(&mut self, f: impl FnOnce(&mut Lanceur, &Contexte) -> T) -> Option<T> {
        let Ui { cfg, icones, applis, releves, menu, .. } = self;
        match menu.contenu()? { Contenu::Lanceur(l) => Some(f(l, &Contexte { cfg, applis, icones, releves })), _ => None }
    }
    /// Action sous ce point de la fenêtre du menu.
    pub fn action_menu(&self, (x, y): (i32, i32)) -> Action {
        self.menu.zones.sous((x as f32 / self.menu.ech, y as f32 / self.menu.ech)).map(|z| z.1).unwrap_or(Action::Rien)
    }
    /// Prévient le menu qu'un travail à part est fini.
    pub fn reveille_menu(&self) -> impl Fn() + Send + 'static {
        let h = self.menu.hwnd.0 as isize;
        move || unsafe { let _ = PostMessageW(Some(hw(h)), WM_REVEIL, WPARAM(0), LPARAM(0)); }
    }
}
