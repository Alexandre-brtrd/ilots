//! Ce que fait un clic. Tout ici tourne hors de l'emprunt : l'état se lit d'abord, Windows agit ensuite.
use super::*;
use crate::socle::{fichiers::dossier, formats::hs};
use crate::systeme::{fenetres::*, nos_fenetres::*, processus::*};
use crate::releves::{ia, media::Ordre, menage, presse, rapides, sansfil::*};
use crate::barre::Zone;
use crate::menus::{self, Action, Menage};
use crate::ile::Suite;
use std::time::Duration;
use crate::applis;
use windows::Win32::System::{Power::SetSuspendState, Shutdown::LockWorkStation};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::core::w;

pub unsafe fn execute(a: Action) {
    if a.ferme_le_menu() { avec(|u| u.quitte_pour_clic()); }
    match a {
        Action::Rien | Action::Position | Action::Volume | Action::Luminosite | Action::VolumeDe(_) | Action::Regle(_) | Action::Repos(menus::Choix::Curseur(_)) | Action::Cachee(..) | Action::Referme => {}
        Action::Clic(z) => clic(z),
        Action::Lance(e) => { applis::demarre(&e); avec(|u| u.verifie_liens(Some(&e))); }
        Action::Fenetre(h) => active(hw(h)),
        Action::Ferme(h) => ferme_fenetre(h),
        Action::Quitte(c) => quitte_appli(&c),
        Action::Ouvre(u) => ouvre(&u),
        Action::Gestionnaire => if let Some(g) = avec(|u| u.cfg.gestionnaire_des_taches.clone()) { ouvre(&g); },
        Action::Fichier => lance("notepad.exe".into(), format!("\"{}\"", dossier().join("config.json").display())),
        Action::Terminal => if let Some((e, a)) = avec(|u| ia::commande_claude(&u.cfg.dossier_claude)) { lance(e, a); },
        Action::Energie(i) => energie(i),
        Action::Tuile(i) => match rapides::TUILES[i].2 {
            "wifi" | "bluetooth" | "sombre" => { avec(|u| { rapides::bascule(&u.releves.rapides, &u.releves.ordres_rapides, i); u.redessine_menu(); }); }
            "projeter" => touches(&[VK_LWIN, VK_P]),
            "diffuser" => touches(&[VK_LWIN, VK_K]),
            u => ouvre(u),
        },
        // musique et son
        Action::Pause => ordonne(Ordre::Pause),
        Action::Suivant => ordonne(Ordre::Suivant),
        Action::Precedent => ordonne(Ordre::Precedent),
        Action::Media(id, k) => ordonne(Ordre::Pour(id, k)),
        Action::Muet => { avec(|u| { u.releves.audio.muet(); u.releves.son = u.releves.audio.volume(); u.dessine_barres(); u.redessine_menu(); }); }
        Action::MuetDe(c) => { activites::regle(c, activites::Reglage::Muet); redessine(); }
        // menu réseau
        Action::Appareil(id) => bt(OrdreBt::Bascule(id)),
        Action::Decouvre => bt(OrdreBt::Decouvre),
        Action::Associe(id) => bt(OrdreBt::Associe(id)),
        Action::Wifi(n) => if avec(|u| u.choisit_reseau(&n)) == Some(true) { if let Some(h) = avec(|u| u.menu.hwnd) { prend_clavier(h); } },
        Action::Volet(n) => {
            avec(|u| match n { 1 => u.releves.wifi(OrdreWifi::Lit), 2 => u.releves.bt(OrdreBt::Lit), _ => {} });
            reseau(|r| r.va(n));
        }
        Action::Oeil => reseau(|r| r.mdp_vu = !r.mdp_vu),
        Action::Valide => {
            avec(|u| {
                let r = u.reseau(|r| r.valide()).flatten();
                if let Some((n, m)) = r { u.releves.wifi(OrdreWifi::Connecte(n, Some(m))); }
                u.redessine_menu();
            });
        }
        // presse-papiers
        Action::Recopie(i) => presse::recopie(i),
        Action::Efface(i) => { presse::oublie(i); redessine(); }
        Action::EffaceTout => { presse::vide(); redessine(); }
        // ménage
        Action::Menage => { avec(|u| { let m = Menage::neuf(&u.cfg.menage, u.reveille_menu()); u.perf(|p| p.menage = Some(m)); }); }
        Action::Coche(i) => {
            avec(|u| { let c = u.menage(|m| m.coche(i)).flatten(); if let Some((cle, v)) = c { u.change(|c| { c.menage.insert(cle, v); }); } });
        }
        Action::Balaie => { avec(|u| { let r = u.reveille_menu(); u.menage(|m| m.ferme(r)); }); }
        // Démarrer et « + »
        Action::Toutes => { avec(|u| { u.lanceur(|l, _| { l.toutes = !l.toutes; l.defile = 0; }); u.redessine_menu(); }); }
        Action::Choisit(i) => { avec(|u| { let e = u.releves.catalogue.lock().unwrap().get(i).cloned(); if let Some(e) = e { u.epingle(e, true); } }); }
        Action::Reglage(i) => { avec(|u| u.bascule(|c| menus::reglages::bascule(c, i))); }
        Action::Controle(i) => { avec(|u| u.bascule(|c| menus::controle::bascule(c, i))); }
        Action::Reglages => montre_reglages(),
        Action::PageRepos => montre_page_repos(),
        Action::Repos(menus::Choix::Voir) => ouvre_repos(true),
        Action::Repos(x) => { avec(|u| u.regle_repos(x)); }
        Action::Arret => if avec(|u| u.arme_arret()) == Some(true) { quitte(); },
        Action::Mois(d) => { avec(|u| { if let Some(Contenu::Heure { mois }) = u.menu.contenu() { *mois += d; } u.redessine_menu(); }); }
    }
}
fn ouvre(quoi: &str) { lance(quoi.into(), String::new()); }
unsafe fn redessine() { avec(|u| u.redessine_menu()); }
fn ordonne(o: Ordre) { unsafe { avec(|u| { u.releves.ordonne(o); u.dessine_barres(); u.redessine_menu(); }); } }
fn bt(o: OrdreBt) { avec(|u| u.releves.bt(o)); }
unsafe fn reseau(f: impl FnOnce(&mut menus::Reseau)) { avec(|u| { u.reseau(f); u.redessine_menu(); }); }

/// Clic sur un élément de la barre, ou d'un groupe.
unsafe fn clic(z: Zone) {
    let (menu_demarrer, recherche) = avec(|u| (u.cfg.menu_demarrer, u.cfg.recherche)).unwrap_or_default();
    match z {
        Zone::Ajouter => ouvre_recherche(z),
        Zone::Demarrer if menu_demarrer => ouvre_recherche(z),
        Zone::Recherche if recherche => ouvre_recherche(z),
        Zone::Demarrer => touches(&[VK_LWIN]),
        Zone::Recherche => touches(&[VK_LWIN, VK_S]),
        Zone::Perf => execute(Action::Gestionnaire),
        Zone::Reseau => ouvre("ms-settings:network-wifi"),
        Zone::Batterie => ouvre("ms-settings:powersleep"),
        Zone::Son => touches(&[VK_LCONTROL, VK_LWIN, VK_V]),
        Zone::Heure => touches(&[VK_LWIN, VK_N]),
        Zone::Ia => {
            let u = avec(|u| u.releves.ia.lock().unwrap().iter().find(|x| !x.ouvrir.is_empty()).map(|x| x.ouvrir.clone())).flatten();
            if let Some(x) = u { ouvre(&x); }
        }
        Zone::Musique => match avec(|u| menus::activites::fenetre_du_morceau(&u.cx())).flatten() {
            Some((Some(h), _)) => active(hw(h)),
            Some((None, id)) if !id.is_empty() && !id.contains(".exe") => ouvre(&format!("shell:AppsFolder\\{id}")),
            _ => {}
        },
        Zone::Epinglee(c) | Zone::Ouverte(c) => clic_appli(&c),
        // au survol il est déjà ouvert ; un clic rapide ne doit pas attendre
        Zone::Controle => { avec(|u| if !u.menu.est(&z) { if let Some(n) = u.barre_du_curseur() { u.ouvre_menu(n, z); } }); }
        Zone::Groupe(_) | Zone::Presse | Zone::Cachees | Zone::Reglages | Zone::Repos => {}
    }
}
/// Appli fermée : la lancer. Devant : la réduire, ou passer à sa fenêtre suivante. Sinon : la mettre devant.
unsafe fn clic_appli(c: &str) {
    if GetKeyState(VK_SHIFT.0 as i32) < 0 { nouvelle(c); return; }
    let Some(a) = avec(|u| u.applis.appli(c).cloned()).flatten() else { return };
    // réduite, une fenêtre peut rester « au premier plan » pour Windows : elle ne compte pas
    let devant = Some(GetForegroundWindow()).filter(|f| !IsIconic(*f).as_bool()).map(|f| f.0 as isize);
    match a.fens.iter().position(|f| Some(f.h) == devant) {
        _ if a.fens.is_empty() => nouvelle(c),
        Some(_) if a.fens.len() == 1 => { let _ = ShowWindowAsync(hw(a.fens[0].h), SW_MINIMIZE); }
        Some(i) => active(hw(a.fens[(i + 1) % a.fens.len()].h)),
        // la dernière utilisée est la plus haute dans la pile
        None => if let Some(h) = toutes().into_iter().find(|h| a.fens.iter().any(|f| f.h == h.0 as isize)) { active(h); },
    }
}
unsafe fn energie(i: usize) {
    if avec(|u| { let ok = u.lanceur(|l, _| l.arme(i)); u.redessine_menu(); ok }).flatten() != Some(true) { return; }
    avec(|u| u.ferme_menu());
    match i {
        0 => ouvre("ms-settings:"),
        1 => { let _ = LockWorkStation(); }
        2 => { std::thread::spawn(|| { let _ = SetSuspendState(false, false, false); }); }
        i => lance("shutdown.exe".into(), format!("/{} /t 0", if i == 3 { "r" } else { "s" })),
    }
}
/// Menus où l'on tape : ils doivent recevoir le clavier, donc passer au premier plan.
pub unsafe fn ouvre_recherche(z: Zone) {
    if let Some(Some(h)) = avec(|u| { u.bascule_recherche(z); u.menu.ouvert.is_some().then_some(u.menu.hwnd) }) { prend_clavier(h); }
}
/// Page de réglages, avec le clavier : Échap la ferme.
pub unsafe fn montre_reglages() { if let Some(h) = avec(|u| { u.ouvre_reglages(); u.menu.hwnd }) { prend_clavier(h); } }
/// Nouvelle fenêtre d'une appli.
pub unsafe fn nouvelle(c: &str) {
    let e = avec(|u| u.applis.appli(c).and_then(|a| a.epingle.clone().or_else(|| applis::epingle_de(a)))).flatten();
    if let Some(e) = e { applis::demarre(&e); avec(|u| u.verifie_liens(Some(&e))); }
}
/// Ferme une fenêtre comme le ferait sa croix.
pub unsafe fn ferme_fenetre(h: isize) {
    if let Err(e) = PostMessageW(Some(hw(h)), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0)) {
        if e.code() == ERROR_ACCESS_DENIED.to_hresult() {
            // appli lancée en administrateur : Windows bloque l'ordre, on passe par une autorisation
            let mut pid = 0;
            GetWindowThreadProcessId(hw(h), Some(&mut pid));
            avec(|u| u.ferme_menu());
            std::thread::spawn(move || { let _ = ShellExecuteW(None, w!("runas"), w!("taskkill.exe"), &hs(&format!("/pid {pid}")), None, SW_HIDE); });
        }
        return;
    }
    avec(|u| u.retire_fenetre(h));
    // si l'appli demande « Enregistrer ? », sa question passe devant au lieu de rester cachée
    apres(Duration::from_millis(700), h, || {});
}
/// Quitte une appli pour de bon : ses fenêtres se ferment comme avec la croix, puis ce qui reste en arrière-plan s'arrête.
unsafe fn quitte_appli(cle: &str) {
    let Some(a) = avec(|u| u.applis.appli(cle).cloned()).flatten() else { return };
    // dans un groupe, le menu reste ouvert pour en quitter plusieurs
    avec(|u| if !matches!(u.menu.zone(), Some(Zone::Groupe(_))) { u.quitte_pour_clic(); });
    let cibles = menage::cibles(&a);
    // Steam a son propre ordre d'arrêt, qui termine proprement les téléchargements
    if let Some(s) = cibles.iter().find(|c| c.1.to_lowercase().ends_with("\\steam.exe")) { lance(s.1.clone(), "-shutdown".into()); return; }
    for f in &a.fens { ferme_fenetre(f.h); }
    let fenetres = !a.fens.is_empty();
    apres(Duration::from_millis(250), 0, move || menage::acheve(cibles, fenetres));
}
/// Sur un fil à part : `f`, une pause, puis le centre vérifie ce que `h` est devenue.
fn apres(d: Duration, h: isize, f: impl FnOnce() + Send + 'static) {
    let c = hors(|h| h.centre.get());
    std::thread::spawn(move || {
        f();
        std::thread::sleep(d);
        unsafe { let _ = PostMessageW(Some(hw(c)), WM_FERMEE, WPARAM(0), LPARAM(h)); }
    });
}
/// Fenêtre qu'on vient de fermer : si elle est encore là, c'est qu'elle pose une question.
pub unsafe fn suit_fermeture(h: isize) {
    let f = hw(h);
    if IsWindow(Some(f)).as_bool() && IsWindowVisible(f).as_bool() && (dialogue(f) != f || !IsWindowEnabled(f).as_bool()) {
        avec(|u| { u.applis.fermees.remove(&h); u.ferme_menu(); });
        active(f);
    }
    avec(|u| { u.maj_applis(); u.maj_tourne(true); u.rafraichit(); u.suit_fenetres(); });
}

// ---- Alt+Tab ----
/// Met devant la fenêtre choisie avec Alt+Tab.
pub unsafe fn valide_alt() {
    let Some(h) = avec(|u| u.fin_alt()).flatten() else { return };
    premier_plan(h);
    avec(|u| u.applis.note_active(h));
}
/// Ce que demande un clic dans l'île.
pub unsafe fn suite_ile(s: Suite) {
    match s {
        Suite::Rien => {}
        Suite::Capture => touches(&[VK_LWIN, VK_LSHIFT, VK_S]),
        Suite::Verrou => { let _ = LockWorkStation(); }
        Suite::Claude => execute(Action::Terminal),
        Suite::Lance(c) => ouvre(&c),
        Suite::Clavier => if let Some(h) = avec(|u| u.ile.hwnd) { prend_clavier(h); },
        Suite::Rend(f) => if IsWindow(Some(hw(f))).as_bool() { let _ = SetForegroundWindow(hw(f)); },
        Suite::Active(h) => active(hw(h)),
    }
}
/// Touche tapée dans un menu.
pub unsafe fn frappe(a: Option<Option<Action>>) { if let Some(Some(a)) = a { execute(a); } }

impl Ui {
    /// Un clic emmène ailleurs : le menu se ferme, et ne se rouvre pas sous la souris immobile.
    pub unsafe fn quitte_pour_clic(&mut self) { self.ferme_menu(); self.survol.tait = self.zone_souris(); }
    /// Premier clic sur « Quitter » : rien que la question. Vrai au second.
    unsafe fn arme_arret(&mut self) -> bool {
        let Some(Contenu::Controle { arme }) = self.menu.contenu() else { return false };
        if std::mem::replace(arme, true) { return true; }
        self.redessine_menu();
        false
    }
    fn reseau<T>(&mut self, f: impl FnOnce(&mut menus::Reseau) -> T) -> Option<T> { match self.menu.contenu()? { Contenu::Reseau(r) => Some(f(r)), _ => None } }
    unsafe fn perf(&mut self, f: impl FnOnce(&mut menus::Perf)) { if let Some(Contenu::Perf(p)) = self.menu.contenu() { f(p); } self.redessine_menu(); }
    unsafe fn menage<T>(&mut self, f: impl FnOnce(&mut Menage) -> T) -> Option<T> {
        let r = match self.menu.contenu()? { Contenu::Perf(p) => p.menage.as_mut().map(f), _ => None };
        self.redessine_menu();
        r
    }
    /// Clic sur un réseau. Vrai s'il faut le clavier, pour un mot de passe.
    unsafe fn choisit_reseau(&mut self, ssid: &str) -> bool {
        let Some(n) = self.releves.sansfil.lock().unwrap().reseaux.iter().find(|n| n.ssid == ssid).cloned() else { return false };
        let cle = !n.connecte && n.profil.is_empty() && n.protege && !n.entreprise();
        if n.connecte { self.releves.wifi(OrdreWifi::Deconnecte); }
        else if cle { self.reseau(|r| r.demande(n)); }
        else if n.profil.is_empty() && n.protege { ouvre("ms-availablenetworks:"); }
        else { self.releves.wifi(OrdreWifi::Connecte(n, None)); }
        self.redessine_menu();
        cle
    }
    /// Ajoute une appli à la barre. Avec `retire`, la retire si elle y est déjà.
    pub unsafe fn epingle(&mut self, e: config::Epingle, retire: bool) { self.change(|c| applis::ajoute(c.epingles.get_or_insert_with(Vec::new), e, retire)); }

    // ---- Alt+Tab ----
    /// 0 suivant, 1 précédent, 2 annuler, 3 à 6 flèches.
    pub unsafe fn touche_alt(&mut self, k: usize) {
        if self.alt.ouvert() { if k == 2 { self.ferme_alt(); } else { self.alt.deplace(k); } return; }
        if k > 1 { return; }
        self.ferme_alt();
        self.fin_clavier();
        self.ferme_menu();
        if self.en_jeu || self.barres.is_empty() { return; }
        let f = GetForegroundWindow();
        if !f.is_invalid() { self.applis.note_active(f); }
        let l = self.applis.suivi.fenetres();
        let (a, _, cx) = self.vue_alt();
        a.prepare(&cx, l, k == 1);
        self.accorde_releves();
    }
    /// Écran où montrer le panneau : celui du curseur.
    unsafe fn ecran_alt(&self) -> Option<(RECT, f32)> {
        let p = souris();
        self.barres.iter().find(|b| dedans(&b.rc, p)).or(self.barres.first()).map(|b| (b.rc, b.ech))
    }
    pub unsafe fn montre_alt(&mut self) {
        let Some(e) = self.ecran_alt() else { return };
        let (a, g, cx) = self.vue_alt();
        a.montre(g, &cx, e);
    }
    pub unsafe fn ferme_alt(&mut self) { self.alt.ferme(&mut self.g); self.accorde_releves(); }
    /// Rend la fenêtre à mettre devant.
    unsafe fn fin_alt(&mut self) -> Option<HWND> {
        let (h, ferme) = self.alt.fin()?;
        if ferme { self.ferme_alt(); }
        Some(h)
    }
    pub unsafe fn tic_alt(&mut self) { if self.alt.tic() { self.ferme_alt(); } }
    /// Rend la fenêtre à fermer.
    pub unsafe fn retire_alt(&mut self) -> Option<isize> {
        let e = self.ecran_alt()?;
        let (a, g, cx) = self.vue_alt();
        let r = a.retire(g, &cx, e);
        self.accorde_releves();
        r
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    /// Ces actions ferment le menu avant d'agir ; toutes les autres le laissent ouvert.
    #[test]
    fn fermetures() {
        let z = |z: Zone| Action::Clic(z);
        for a in [
            Action::Fenetre(1), Action::Ouvre("x".into()), Action::Gestionnaire, Action::Fichier, Action::Terminal, Action::Lance(Default::default()),
            Action::Tuile(3), z(Zone::Son), z(Zone::Epinglee("a".into()))
        ] { assert!(a.ferme_le_menu(), "{a:?}"); }
        for a in [
            Action::Rien, Action::Ferme(1), Action::Quitte("a".into()), Action::Tuile(2), Action::Reglage(0), Action::Muet, Action::Mois(1),
            Action::Energie(4), z(Zone::Groupe("g".into())), z(Zone::Presse)
        ] { assert!(!a.ferme_le_menu(), "{a:?}"); }
    }
}
