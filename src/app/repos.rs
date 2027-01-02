//! Quand ouvrir et fermer l'écran de veille.
use super::*;
use crate::ile::Pomo;
use crate::menus;
use crate::barre::Zone;
use crate::releves::{lien_fond, meteo};
use crate::repos::*;
use crate::socle::formats::decompte;
use crate::systeme::{crochet, fenetres::*, nos_fenetres::*};
use windows::core::w;

/// Chaque seconde, quand l'utilisateur est là.
pub unsafe fn seconde_repos(n: u32) {
    let Some((ouverte, voulue, eveil, joue)) = avec(|u| (u.repos.ouverte(), u.veille_voulue(), u.ile.eveil, u.releves.musique_joue())) else { return };
    if ouverte { avec(|u| u.bat_repos(n)); return; }
    // « Rester éveillé » retient l'écran à notre demande : on ne sait plus si un film joue, alors toute lecture compte pour un film
    if voulue && !(if eveil { joue } else { ecran_retenu() }) && bureau_ouvert() { ouvre_repos(false); }
}
/// Lit l'écran et prépare les fonds avant d'emprunter l'état : cela prend un instant.
/// `retour` : essai lancé depuis la page de réglages, qui reviendra ensuite.
pub unsafe fn ouvre_repos(retour: bool) {
    let Some((c, anime, ouverte)) = avec(|u| { u.ferme_menu(); u.ferme_alt(); (u.cfg.repos.clone(), u.cfg.fond, u.repos.ouverte()) }) else { return };
    if ouverte { return; }
    laisse_partir();
    let style = WS_EX_LAYERED | WS_EX_TOPMOST;
    // sans style d'outil, les fonds animés nous voient couvrir l'écran et se mettent en pause
    let l: Vec<_> = ecrans().into_iter().map(|e| (Fond::de(&c, e, anime), cree(CLASSE_REPOS, w!(""), style), cree(CLASSE_REPOS, w!(""), style))).collect();
    avec(|u| {
        let m = u.minuteur_repos();
        let Ui { cfg, g, icones, applis, releves, repos, .. } = u;
        repos.retour = retour;
        repos.ouvre(g, &Contexte { cfg, applis, icones, releves }, l, m);
        // l'île s'efface : elle passerait par-dessus
        u.verifie_jeu();
        u.meteo_fraiche();
    });
    crochet::garde(true);
    lien_fond::envoie(REGARDE);
}
/// Nos menus viennent de se fermer : ils ne doivent plus être à l'image quand on la lit.
unsafe fn laisse_partir() { for _ in 0..2 { let _ = windows::Win32::Graphics::Dwm::DwmFlush(); } }
/// Quelqu'un est revenu : fondu de sortie, puis `fin_repos`.
pub unsafe fn quitte_repos() { crochet::garde(false); avec(|u| u.repos.sort()); }
/// `calme` : fin normale, après le fondu. Sinon l'écran s'éteint ou change, et on ne rouvre rien.
pub unsafe fn fin_repos(calme: bool) {
    crochet::garde(false);
    let Some((l, retour)) = avec(|u| (u.repos.vide(), std::mem::take(&mut u.repos.retour))) else { return };
    if l.is_empty() { return; }
    for h in l { let _ = DestroyWindow(h); }
    avec(|u| { u.verifie_jeu(); u.au_dessus(); u.dessine_barres(); });
    lien_fond::envoie(REGARDE);
    if calme && retour { montre_page_repos(); }
}
/// Page de réglages de l'écran de veille. Les fonds se lisent avant qu'elle ne couvre l'écran.
pub unsafe fn montre_page_repos() {
    let Some((c, anime, ou)) = avec(|u| { u.ferme_menu(); (u.cfg.repos.clone(), u.cfg.fond, u.barre_du_curseur().map(|n| (n, u.barres[n].ecran))) }) else { return };
    let Some((n, id)) = ou else { return };
    laisse_partir();
    let Some(e) = ecrans().into_iter().find(|e| e.id == id) else { return };
    let lit = |f: u8| Source::lit(&config::Repos { fond: f, ..c.clone() }, &e, anime);
    let fonds = [lit(0), lit(1), lit(2)];
    let eteint = ecran_eteint_apres();
    let h = avec(|u| {
        u.ouvre_menu(n, Zone::Repos);
        let m = u.minuteur_repos();
        if let Some(Contenu::Repos(p)) = u.menu.contenu() { p.charge(fonds, m, eteint); }
        u.redessine_menu();
        u.meteo_fraiche();
        u.menu.hwnd
    });
    if let Some(h) = h { prend_clavier(h); }
}
impl Ui {
    fn veille_voulue(&self) -> bool {
        let c = &self.cfg.repos;
        // un jeu ou un film en plein écran, même sur un seul écran 
        if !c.actif || self.en_jeu || self.barres.iter().any(|b| !b.visible) { return false; }
        unsafe { dernier_geste().1 as f32 >= c.attente_min * 60_000.0 }
    }
    unsafe fn bat_repos(&mut self, n: u32) {
        let c = &self.cfg.repos;
        let m = self.minuteur_repos();
        let joue = c.musique && self.releves.musique_joue();
        if n % 3 == 0 { self.repos.devant(); }
        if n % 600 == 0 { self.meteo_fraiche(); }
        // rien ne bouge : une image toutes les cinq secondes suffit, et la minute n'a jamais plus d'une seconde de retard
        let minute = crate::socle::formats::heure().wMinute != self.repos.minute;
        if !(c.secondes || joue || m.is_some() || minute || n % 5 == 0) { return; }
        let Ui { cfg, g, icones, applis, releves, repos, .. } = self;
        repos.dessine(g, &Contexte { cfg, applis, icones, releves }, m);
    }
    /// Pomodoro, sinon minuteur.
    fn minuteur_repos(&self) -> Option<(String, String)> {
        let p = |p: &Pomo| (p.phase.nom().to_string(), decompte(p.d.reste()));
        self.ile.pomo.as_ref().filter(|p| p.d.marche()).map(p)
            .or_else(|| self.ile.minuteur.as_ref().filter(|m| m.marche()).map(|m| ("Minuteur".into(), decompte(m.reste()))))
    }
    fn meteo_fraiche(&self) {
        if !self.cfg.repos.meteo { return; }
        let vieux = { let m = self.releves.meteo.lock().unwrap(); m.ville.is_some() && !m.occupe && m.releve.is_none_or(|r| r.elapsed().as_secs() > 1800) };
        if vieux { self.releves.meteo(meteo::Demande::Rafraichit); }
    }
    /// Toutes les 80 ms pendant la veille. Vrai si quelqu'un est revenu.
    pub unsafe fn guette_retour(&mut self) -> bool { self.repos.reveille(souris(), dernier_geste().0) }
    pub unsafe fn regle_repos(&mut self, x: menus::Choix) { self.change(|c| menus::repos::applique(c, x)); }
}
