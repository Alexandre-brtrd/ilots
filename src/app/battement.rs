//! La seconde qui bat, l'absence, et l'arrêt.
use super::*;
use crate::socle::fichiers::journal;
use crate::systeme::{barre_windows, crochet, fenetres::*, nos_fenetres::*, zone_cachee};
use crate::releves::rapides;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Chaque seconde. En jeu ou en l'absence de l'utilisateur, il n'en reste presque rien.
pub unsafe fn seconde() {
    let n = hors(|h| { h.tic.set(h.tic.get().wrapping_add(1)); h.tic.get() });
    if hors(|h| h.absent.get()) {
        // un signe de vie sur un bureau ouvert : l'annonce du retour s'est perdue
        let mut i = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        let vu = GetLastInputInfo(&mut i).as_bool() && GetTickCount().wrapping_sub(i.dwTime) < 1500;
        if !(vu && bureau_ouvert()) { avec(|u| u.seconde_ile(n)); veille_gardien(); return; }
        hors(|h| { h.verrou.set(false); h.eteint.set(false); });
        absence();
    }
    let jeu = avec(|u| { u.bat(n); u.en_jeu }).unwrap_or(true);
    accorde(false);
    if !jeu { zone_cachee::devant(); barre_windows::recache(); }
    veille_gardien();
}
impl Ui {
    unsafe fn bat(&mut self, n: u32) {
        self.verifie_jeu();
        self.seconde_ile(n);
        if !self.releves.lien.veille(self.cfg.fond) {
            self.change(|c| c.fond = false);
            let (i, g, cx) = self.vue_ile();
            i.previent(g, &cx, "Fond animé désactivé", "Il s'est arrêté trois fois de suite");
        }
        if !self.en_jeu {
            self.releves.maj_pc();
            self.maj_applis();
            if n % 3 == 0 { self.maj_tourne(false); }
            if n % 5 == 0 && self.menu.ouvert.is_none() { self.au_dessus(); }
            self.rafraichit();
            self.allege();
        }
        VEILLE.ile.store(self.ile.visible, Relaxed);
        VEILLE.presse.store(self.cfg.presse_papiers, Relaxed);
        // en jeu, la touche Windows reste celle de Windows
        let c = &self.cfg;
        let voulu = crochet::Voulu {
            win: c.menu_demarrer, e: !c.explorateur.is_empty(), s: c.recherche, t: true, alt_tab: c.alt_tab, volume: self.ile.visible
        };
        crochet::veut(if self.en_jeu { Default::default() } else { voulu });
    }
    unsafe fn seconde_ile(&mut self, n: u32) {
        let menu = self.menu.ouvert.is_some();
        let (i, g, cx) = self.vue_ile();
        i.seconde(g, &cx, n, menu);
    }
    /// Contenu qui change tout seul (mesures, relevés, horloge).
    pub unsafe fn rafraichit(&mut self) {
        if self.en_jeu { return; }
        self.rattrape_survol();
        let (a, g, cx) = self.vue_alt();
        a.rafraichit(g, &cx);
        let (i, g, cx) = self.vue_ile();
        i.nouvelles(g, &cx);
        // la ville choisie est gardée pour la prochaine fois ; pendant les essais, personne n'écoute
        let v = self.releves.meteo.lock().unwrap().ville.clone();
        if v != self.cfg.ville && self.releves.ordres_meteo.is_some() { self.change(|c| c.ville = v); }
        self.dessine_barres();
        self.rafraichit_menu();
    }
    /// Les noms de fichiers restent deux minutes après la dernière recherche, puis rendent leur mémoire.
    fn allege(&mut self) {
        if self.menu.oubli.is_some_and(|t| t.elapsed().as_secs() > 120) { self.menu.oubli = None; recherche::oublie(&self.releves.index); }
    }
}

/// Suspend les relevés tant que l'écran est éteint ou la session verrouillée ; au retour, tout repart à neuf.
pub unsafe fn absence() {
    let a = hors(|h| h.verrou.get() || h.eteint.get());
    if hors(|h| h.absent.replace(a)) == a { return; }
    if a { avec(|u| { u.fin_clavier(); u.ferme_menu(); }); }
    VEILLE.absent.store(a, Relaxed);
    if a { return; }
    crochet::remet_a_zero();
    avec(|u| { u.releves.ordonne(media::Ordre::Regarde); let _ = u.releves.ordres_rapides.send(rapides::Ordre::Lit); });
    SetTimer(Some(centre()), T_ECRANS, 300, None);
}
unsafe fn veille_gardien() {
    if WaitForSingleObject(HANDLE(hors(|h| h.gardien.get()) as *mut _), 0) != WAIT_OBJECT_0 { return; }
    if let Some(g) = barre_windows::lance_gardien() { let _ = CloseHandle(HANDLE(hors(|h| h.gardien.replace(g.0 as isize)) as *mut _)); }
}
/// Range tout et rend la barre de Windows. `attendre` : laisse à l'Explorateur le temps de revenir s'il redémarre.
pub unsafe fn ferme_tout(attendre: bool) {
    // rien ne doit recacher la barre de Windows une fois rendue
    if hors(|h| h.fin.replace(true)) { return; }
    crochet::remet_a_zero();
    crochet::veut(Default::default());
    let _ = KillTimer(Some(centre()), T_LENT);
    let l: Vec<isize> = hors(|h| h.reserves.borrow().iter().map(|x| x.0).collect());
    for h in l { let _ = ShowWindow(hw(h), SW_HIDE); libere(hw(h)); }
    zone_cachee::detruit();
    barre_windows::rend(attendre);
    poste(CLASSE_FOND, WM_CLOSE, 0, 0);
    journal("arrêt normal");
}
pub unsafe fn quitte() { ferme_tout(true); PostQuitMessage(0); }
