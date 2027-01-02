//! Les fenêtres d'Îlots : chaque procédure aiguille un message de Windows vers ce qui doit s'en occuper.
use super::{aiguillage::*, contextuel::{menu_contexte, options}, *};
use crate::socle::fichiers::journal;
use crate::systeme::{animation, barre_windows, fenetres::*, nos_fenetres::*, processus::*, zone_cachee};
use crate::releves::rapides;
use crate::fond::biblio::reconnu;
use crate::barre::{self, Zone};
use crate::menus::Action;
use std::time::Duration;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Power::POWERBROADCAST_SETTING;
use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::ABN_FULLSCREENAPP;
use windows::core::*;

pub unsafe fn classes() {
    let noir = HBRUSH(GetStockObject(BLACK_BRUSH).0);
    let l: [(PCWSTR, unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT); 7] =
        [(CLASSE_CENTRE, p_centre), (CLASSE_BARRE, p_barre), (CLASSE_MENU, p_menu), (CLASSE_ILE, p_ile), (CLASSE_ALT, p_alt), (CLASSE_VIGNETTES, p_vignettes), (CLASSE_REPOS, p_repos)];
    for (n, p) in l { inscrit_classe(&WNDCLASSW { lpfnWndProc: Some(p), lpszClassName: n, hbrBackground: noir, ..Default::default() }); }
}
/// La fenêtre n'est plus celle qui reçoit le clavier.
fn perd_le_clavier(w: WPARAM) -> bool { w.0 & 0xFFFF == 0 }

unsafe extern "system" fn p_centre(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if hors(|h| h.fin.get()) { return DefWindowProcW(h, m, w, l); }
    match m {
        WM_TIMER => match w.0 {
            T_LENT => seconde(),
            T_ECRANS => { let _ = KillTimer(Some(h), T_ECRANS); refait_ecrans(); }
            T_SHELL => {
                let _ = KillTimer(Some(h), T_SHELL);
                hors(|h| h.groupe.set(false));
                if !hors(|h| h.absent.get()) { avec(|u| if !u.en_jeu { u.maj_applis(); u.dessine_barres(); }); }
            }
            _ => {}
        },
        WM_REVEIL => { avec(|u| u.rafraichit()); }
        WM_ZONE => { avec(|u| if u.menu.est(&Zone::Cachees) { u.redessine_menu(); }); }
        WM_FERMEE => suit_fermeture(l.0),
        // nouvelles des fonds
        WM_FOND_ETAT => { avec(|u| u.releves.lien.nouvelles(w.0 as u8, l.0 as u32)); }
        WM_FOND_ALLUME => { avec(|u| { u.change(|c| c.fond = w.0 == 1); u.rafraichit(); }); }
        // clavier
        WM_ILE => { avec(|u| u.touche_ile(w.0)); }
        WM_ALT if w.0 == 7 => if let Some(Some(f)) = avec(|u| u.retire_alt()) { ferme_fenetre(f); },
        WM_ALT => { avec(|u| u.touche_alt(w.0)); }
        WM_ALT_FIN => valide_alt(),
        WM_EXPLORER => if let Some(e) = avec(|u| u.cfg.explorateur.clone()) { lance(e, String::new()); },
        WM_CLAVIER => if let Some(Some(z)) = avec(|u| u.au_clavier(w.0)) { execute(Action::Clic(z)); },
        WM_RECHERCHE => ouvre_recherche(Zone::Recherche),
        // relancée depuis le menu Démarrer alors qu'elle tourne déjà
        WM_REGLAGES => montre_reglages(),
        WM_REPOS => quitte_repos(),
        WM_DEMARRER => ouvre_recherche(Zone::Demarrer),
        // écrans et réglages de Windows
        WM_DISPLAYCHANGE | WM_DPICHANGED => { fin_repos(false); SetTimer(Some(h), T_ECRANS, 600, None); }
        // place réservée par une barre : c'est nous
        WM_SETTINGCHANGE if w.0 == SPI_SETWORKAREA.0 as usize => {}
        // thème changé ailleurs : le bouton « Sombre » repart du bon état
        WM_SETTINGCHANGE => { animation::lit_anime(); avec(|u| { let _ = u.releves.ordres_rapides.send(rapides::Ordre::Lit); }); }
        // session verrouillée ou écran éteint : plus personne ne regarde
        WM_WTSSESSION_CHANGE if matches!(w.0 as u32, WTS_SESSION_LOCK | WTS_SESSION_UNLOCK) => {
            hors(|h| h.verrou.set(w.0 as u32 == WTS_SESSION_LOCK));
            absence();
        }
        WM_POWERBROADCAST => {
            if w.0 as u32 == PBT_POWERSETTINGCHANGE && l.0 != 0 {
                let s = &*(l.0 as *const POWERBROADCAST_SETTING);
                if s.PowerSetting == GUID_CONSOLE_DISPLAY_STATE { hors(|h| h.eteint.set(s.Data[0] == 0)); absence(); }
            }
            return LRESULT(1);
        }
        WM_CLOSE => quitte(),
        // la session se ferme : pas le temps d'attendre l'Explorateur, le témoin sur le disque suffira au prochain démarrage
        WM_ENDSESSION if w.0 != 0 => { ferme_tout(false); PostQuitMessage(0); }
        WM_QUERYENDSESSION => return LRESULT(1),
        // messages enregistrés auprès de Windows, au-delà de 0xC000
        _ if m >= 0xC000 && m == hors(|h| h.m_shell.get()) => nouvelle_fenetre(h, w.0 as u32, l.0),
        _ if m >= 0xC000 && m == hors(|h| h.m_barre.get()) => explorer_redemarre(),
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
/// Windows annonce une fenêtre ouverte, fermée, renommée, ou qui réclame l'attention.
unsafe fn nouvelle_fenetre(h: HWND, quoi: u32, f: isize) {
    const REDESSINEE: u32 = 6;
    const CLIGNOTE: u32 = 0x8006;
    avec(|u| match quoi {
        CLIGNOTE => { u.applis.clignote.insert(f); }
        REDESSINEE if u.applis.actif == f => { u.applis.clignote.remove(&f); }
        _ => {}
    });
    // un titre animé en envoie plusieurs par seconde : on les regroupe
    if !hors(|h| h.groupe.replace(true)) { SetTimer(Some(h), T_SHELL, 80, None); }
}
unsafe fn explorer_redemarre() {
    // notre propre annonce ne compte pas
    if hors(|h| h.depart.get()).is_some_and(|d| d.elapsed() <= Duration::from_secs(4)) { return; }
    journal("Explorer a redémarré");
    barre_windows::masque();
    hors(|h| h.reserves.borrow_mut().clear());
    reserve();
    surveille_explorer();
    zone_cachee::devant();
}

unsafe extern "system" fn p_barre(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if let Some(r) = commun(m) { return r; }
    match m {
        WM_MOUSEMOVE => { avec(|u| { u.souris_bouge(h); u.suit_souris(h); }); }
        WM_TIMER if w.0 == T_SURVOL => { avec(|u| u.tic_survol(h)); }
        WM_TIMER if w.0 == T_TEINTE => { let _ = KillTimer(Some(h), w.0); avec(|u| { u.verifie_jeu(); u.dessine_barres(); }); }
        WM_BANDE => if avec(|u| barre::tic(&mut u.barres)).is_none() { barre::METRO.recu(); },
        WM_LBUTTONDOWN => if avec(|u| { u.fin_clavier(); u.souris_bouge(h); u.prend(souris()) }) == Some(true) { SetCapture(h); },
        WM_CAPTURECHANGED => { avec(|u| if u.survol.prise.take().is_some() { u.redessine_tout(); }); }
        WM_LBUTTONUP => {
            // avant de rendre la capture : sa perte annulerait le déplacement
            let glisse = avec(|u| u.lache()) == Some(true);
            let _ = ReleaseCapture();
            if !glisse { clic_barre(h, m); }
        }
        WM_MBUTTONUP | WM_RBUTTONUP => clic_barre(h, m),
        WM_MOUSEWHEEL => { let (x, y) = xy(l); avec(|u| { let z = u.zone_ecran(POINT { x, y }).map(|z| z.1); u.molette(molette(w), z) }); }
        WM_DROPFILES => for f in fichiers_deposes(w) { if let Some(e) = crate::applis::epingle_fichier(&f) { avec(|u| u.epingle(e, false)); } },
        WM_BARRE_APPLI => if w.0 as u32 == ABN_FULLSCREENAPP { avec(|u| u.verifie_jeu()); },
        WM_DISPLAYCHANGE | WM_DPICHANGED => { SetTimer(Some(centre()), T_ECRANS, 600, None); }
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
unsafe fn clic_barre(h: HWND, m: u32) {
    match (m, avec(|u| u.zone_souris()).flatten().map(|z| z.1)) {
        // clic droit sur Démarrer : le menu avancé de Windows
        (WM_RBUTTONUP, Some(Zone::Demarrer)) => touches(&[VK_LWIN, VK_X]),
        (WM_RBUTTONUP, z) => menu_contexte(h, z),
        (WM_MBUTTONUP, Some(Zone::Epinglee(c) | Zone::Ouverte(c))) => nouvelle(&c),
        (WM_LBUTTONUP, Some(z)) => execute(Action::Clic(z)),
        _ => {}
    }
}

unsafe extern "system" fn p_menu(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if let Some(r) = commun(m) { return r; }
    match m {
        WM_REVEIL => { avec(|u| u.rafraichit_menu()); }
        WM_TROUVE => { avec(|u| u.trouvailles()); }
        WM_MOUSEMOVE => { avec(|u| u.suit_souris(h)); }
        WM_TIMER if w.0 == T_ANIME => { avec(|u| u.tic_anime()); }
        WM_LBUTTONDOWN => { avec(|u| { let a = u.action_menu(xy(l)); if a.se_glisse() { u.commence_glisse(a); } }); }
        WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => if let Some(a) = avec(|u| u.action_menu(xy(l))) { clic_menu(h, m, a); },
        WM_MOUSEWHEEL => { avec(|u| u.molette(molette(w), None)); }
        WM_KEYDOWN => if let Some(Some(a)) = avec(|u| u.touche_menu(VIRTUAL_KEY(w.0 as u16))) { ouvre_ou_admin(h, a); },
        WM_CHAR => if let Some(c) = caractere(w) { frappe(avec(|u| u.tape(c))); },
        // clic ailleurs : le menu se ferme, sauf si le clic vient de son propre bouton
        // ouverte depuis un autre menu, la page de réglages le voit se refermer : ce n'est pas un clic ailleurs
        WM_ACTIVATE if perd_le_clavier(w) => { avec(|u| if u.menu.fige() && !u.menu.vient_de_s_ouvrir() && u.zone_souris().map(|z| z.1).as_ref() != u.menu.zone() { u.ferme_menu(); }); }
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
unsafe fn clic_menu(h: HWND, m: u32, a: Action) {
    match (a, m) {
        (Action::Cachee(f, id), _) => clic_cachee(f, id, m == WM_RBUTTONUP),
        (Action::Clic(z @ Zone::Epinglee(_)), WM_RBUTTONUP) => menu_contexte(avec(|u| u.barres.first().map(|b| b.hwnd)).flatten().unwrap_or(h), Some(z)),
        (Action::Clic(Zone::Epinglee(c)), WM_MBUTTONUP) => nouvelle(&c),
        (Action::Fenetre(f), WM_MBUTTONUP) => execute(Action::Ferme(f)),
        (Action::Lance(e), WM_RBUTTONUP) => options(h, e),
        (a, WM_LBUTTONUP) => ouvre_ou_admin(h, a),
        _ => {}
    }
}
/// Avec Ctrl+Maj, une appli se lance en administrateur, comme dans Windows.
unsafe fn ouvre_ou_admin(h: HWND, a: Action) {
    let tenues = GetKeyState(VK_CONTROL.0 as i32) < 0 && GetKeyState(VK_SHIFT.0 as i32) < 0;
    match a {
        Action::Lance(e) if tenues && crate::applis::admin_possible(&e) => crate::applis::demarre_admin(&e, h),
        a => execute(a),
    }
}
/// Transmet le clic à une appli cachée.
unsafe fn clic_cachee(f: isize, id: u32, droit: bool) {
    let Some(i) = zone_cachee::liste().into_iter().find(|i| i.hwnd == f && i.id == id) else { return };
    zone_cachee::clic(&i, if droit { &[WM_RBUTTONDOWN, WM_RBUTTONUP] } else { &[WM_LBUTTONDOWN, WM_LBUTTONUP] });
    // clic droit : notre menu reste visible pendant que celui de l'appli est ouvert
    avec(|u| if droit { u.survol.gele = Some((i.pid, Instant::now())); } else { u.ferme_menu(); });
}

unsafe extern "system" fn p_ile(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if let Some(r) = commun(m) { return r; }
    match m {
        WM_ILE_TIC => if avec(|u| { let (i, g, cx) = u.vue_ile(); i.tic(g, &cx) }).is_none() { crate::ile::METRO.recu(); },
        WM_TIMER => { avec(|u| { let (i, g, cx) = u.vue_ile(); i.vit(g, &cx) }); }
        WM_MOUSEMOVE => { avec(|u| { let (i, g, cx) = u.vue_ile(); i.bouge(g, &cx) }); }
        WM_LBUTTONDOWN => if avec(|u| u.ile.appui()) == Some(true) { SetCapture(h); },
        WM_LBUTTONUP => if let Some(s) = avec(|u| u.lache_ile()) { suite_ile(s); },
        WM_CAPTURECHANGED => { avec(|u| { let (i, _, cx) = u.vue_ile(); i.capture_perdue(&cx) }); }
        WM_RBUTTONUP => menu_contexte(h, None),
        WM_MOUSEWHEEL => { avec(|u| u.roule_ile(molette(w), false)); }
        WM_MOUSEHWHEEL => { avec(|u| u.roule_ile(molette(w), true)); }
        WM_CHAR => if let Some(c) = caractere(w) { avec(|u| { let (i, g, cx) = u.vue_ile(); i.tape(g, &cx, c) }); },
        WM_KEYDOWN => if let Some(s) = avec(|u| { let (i, g, cx) = u.vue_ile(); i.touche(g, &cx, VIRTUAL_KEY(w.0 as u16)) }) { suite_ile(s); },
        WM_ACTIVATE if perd_le_clavier(w) && std::env::var_os("ILOTS_ESSAI").is_none() => { avec(|u| { let (i, g, cx) = u.vue_ile(); i.inactive(g, &cx) }); }
        // vidéo ou image déposée sur l'île : elle devient le fond
        WM_DROPFILES => {
            let v: Vec<String> = fichiers_deposes(w).into_iter().filter(|f| reconnu(f) || std::path::Path::new(f).is_dir()).collect();
            if !v.is_empty() { avec(|u| u.releves.lien.lance(ACTIVE, &v)); }
        }
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}

unsafe extern "system" fn p_alt(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if let Some(r) = commun(m) { return r; }
    match m {
        WM_ALT_TIC => if avec(|u| u.tic_alt()).is_none() { crate::bascule::METRO.recu(); },
        WM_TIMER if w.0 == T_ATTENTE => { avec(|u| u.montre_alt()); }
        WM_TIMER if w.0 == T_GARDE => if avec(|u| u.alt.perdu()) == Some(true) { valide_alt(); } else {
            avec(|u| { let (a, g, cx) = u.vue_alt(); a.anime(g, &cx) });
        },
        WM_MOUSEMOVE => { avec(|u| u.alt.survole(false)); }
        WM_LBUTTONUP => if avec(|u| u.alt.survole(true)) == Some(true) { valide_alt(); },
        WM_MBUTTONUP => if let Some(Some(f)) = avec(|u| { u.alt.survole(false); u.retire_alt() }) { ferme_fenetre(f); },
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
unsafe extern "system" fn p_repos(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if let Some(r) = commun(m) { return r; }
    match m {
        WM_REPOS_TIC => match avec(|u| u.repos.tic()) { Some(true) => fin_repos(true),
            // pendant le fondu, la minuterie passe après les images
            Some(false) => if avec(|u| u.guette_retour()) == Some(true) { quitte_repos(); },
            None => crate::repos::METRO.recu() },
        WM_TIMER => if avec(|u| u.guette_retour()) == Some(true) { quitte_repos(); },
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_MOUSEWHEEL => quitte_repos(),
        // pas de flèche au milieu de l'horloge
        WM_SETCURSOR => { SetCursor(None); return LRESULT(1); }
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
/// Les aperçus laissent passer la souris vers le menu.
unsafe extern "system" fn p_vignettes(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m { WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize), WM_CLOSE => LRESULT(0), _ => DefWindowProcW(h, m, w, l) }
}
