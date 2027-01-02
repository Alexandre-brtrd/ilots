//! Menu du clic droit sur la barre et sur l'île. Chaque ligne porte son effet : libellé et action ne peuvent pas diverger.
use super::{aiguillage::*, *};
use crate::socle::{fichiers::{dossier, windir}, formats::hs};
use crate::systeme::{fenetres::*, installation::*, menu_windows::demande, nos_fenetres::*, processus::lance};
use crate::applis::*;
use crate::releves::ia;
use crate::barre::Zone;
use crate::menus::Action;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::core::*;

/// Noms proposés pour un groupe.
const NOMS: [&str; 7] = ["Jeux", "Travail", "École", "Création", "Réseaux", "Musique", "Outils"];

enum Entree {
    Nouvelle, Epingle,
    /// None : dans un nouveau groupe. Vide : hors de son groupe.
    Range(Option<String>),
    /// Nom vide : le groupe est dissous.
    Renomme(&'static str),
    Ferme,
    Gestionnaire, Reglages, Relit, Claude, DossierIa, Branche, Fonds, Repos,
    /// Bascule un réglage.
    Regle(fn(&mut Config) -> &mut bool),
    Demarrage, Desinstalle, Quitte,
    /// Sur une appli, un fichier ou un réglage.
    Sur(Faire, config::Epingle),
}
#[derive(Clone, Copy)]
enum Faire { Ouvre, Admin, Emplacement, Avec, Barre, Copie, Retire, Proprietes, Windows }
use Entree as E;
use Faire as F;
/// Menu en construction : le numéro que rend Windows est le rang de la ligne, plus un.
struct Lignes { m: HMENU, l: Vec<Entree> }
impl Lignes {
    unsafe fn dans(&mut self, m: HMENU, t: &str, coche: bool, e: Entree) {
        self.l.push(e);
        let _ = AppendMenuW(m, MF_STRING | if coche { MF_CHECKED } else { MF_ENABLED }, self.l.len(), &hs(t));
    }
    unsafe fn pose(&mut self, t: &str, e: Entree) { self.dans(self.m, t, false, e); }
    unsafe fn coche(&mut self, t: &str, oui: bool, e: Entree) { self.dans(self.m, t, oui, e); }
    unsafe fn trait_(&self) { let _ = AppendMenuW(self.m, MF_SEPARATOR, 0, None); }
    unsafe fn sous_menu(&mut self, t: &str, f: impl FnOnce(&mut Lignes, HMENU)) {
        let Ok(s) = CreatePopupMenu() else { return };
        f(self, s);
        let _ = AppendMenuW(self.m, MF_POPUP, s.0 as usize, &hs(t));
    }
}
/// Options d'un résultat de recherche ou d'une appli de Démarrer. `epinglee` : déjà dans la barre.
unsafe fn lignes_element(o: &mut Lignes, e: &config::Epingle, epinglee: bool) {
    let n = nature(e);
    let pose = |o: &mut Lignes, t: &str, f: Faire| o.pose(t, E::Sur(f, e.clone()));
    pose(o, "Ouvrir", F::Ouvre);
    if admin_possible(e) { pose(o, "Exécuter en tant qu'administrateur\tCtrl+Maj+Entrée", F::Admin); }
    if n == Nature::Reglage { return; }
    if n == Nature::Fichier { pose(o, "Ouvrir avec…", F::Avec); }
    let ou = emplacement(e);
    if ou.is_some() { pose(o, if n == Nature::Dossier { "Ouvrir le dossier parent" } else { "Ouvrir l'emplacement du fichier" }, F::Emplacement); }
    o.trait_();
    if n == Nature::Appli { pose(o, if epinglee { "Détacher de la barre" } else { "Épingler à la barre" }, F::Barre); }
    if ou.is_some() { pose(o, "Copier le chemin", F::Copie); }
    // les outils de Windows ne se désinstallent pas
    let windows = ou.as_ref().is_some_and(|p| p.to_lowercase().starts_with(&windir().to_lowercase()));
    if n == Nature::Appli && !windows { pose(o, "Désinstaller…", F::Retire); }
    o.trait_();
    if ou.is_some() { pose(o, "Propriétés", F::Proprietes); }
    pose(o, "Toutes les options de Windows…", F::Windows);
}
/// Clic droit dans la recherche ou dans Démarrer. Le menu d'où l'on vient reste ouvert derrière.
pub unsafe fn options(h: HWND, e: config::Epingle) {
    let epinglee = avec(|u| u.cfg.epingles.iter().flatten().any(|x| meme_appli(x, &e))) == Some(true);
    let Ok(m) = CreatePopupMenu() else { return };
    let mut o = Lignes { m, l: vec![] };
    lignes_element(&mut o, &e, epinglee);
    if let Some(e) = choisie(h, o, TPM_RIGHTBUTTON, 0) { fait(e, None, "", h); }
}
/// Montre le menu et rend la ligne cliquée.
unsafe fn choisie(h: HWND, mut o: Lignes, place: TRACK_POPUP_MENU_FLAGS, haut: i32) -> Option<Entree> {
    let p = souris();
    let _ = SetForegroundWindow(h);
    let r = TrackPopupMenu(o.m, TPM_RETURNCMD | place, p.x, p.y - haut, None, h, None).0;
    // sans ce message, un menu suivant se refermerait tout seul
    let _ = PostMessageW(Some(h), WM_NULL, WPARAM(0), LPARAM(0));
    let _ = DestroyMenu(o.m);
    (r > 0 && r as usize <= o.l.len()).then(|| o.l.swap_remove(r as usize - 1))
}
unsafe fn sur(f: Faire, e: config::Epingle, h: HWND) {
    // ces trois-là ont besoin de notre fenêtre au premier plan : le menu se ferme quand la leur prend sa place
    match f {
        F::Admin => return demarre_admin(&e, h),
        F::Proprietes => return demande(&emplacement(&e).unwrap_or_default(), true),
        F::Windows => return demande(&cible(&e), false),
        F::Barre => { avec(|u| { u.epingle(config::Epingle { groupe: String::new(), ..e }, true); u.redessine_menu(); }); return; }
        _ => {}
    }
    let ou = emplacement(&e).unwrap_or_default();
    if let F::Copie = f { crate::releves::presse::copie_texte(h, &ou); }
    avec(|u| u.quitte_pour_clic());
    match f {
        F::Ouvre => demarre(&e),
        F::Avec => lance("rundll32.exe".into(), format!("shell32.dll,OpenAs_RunDLL {ou}")),
        F::Emplacement => lance("explorer.exe".into(), format!("/select,\"{ou}\"")),
        F::Retire => lance("ms-settings:appsfeatures".into(), String::new()),
        _ => {}
    }
}
unsafe fn lignes_groupe(o: &mut Lignes, g: &str) {
    let _ = AppendMenuW(o.m, MF_STRING | MF_GRAYED, 0, &hs(g));
    o.trait_();
    o.sous_menu("Renommer", |o, s| for n in NOMS { o.dans(s, n, n == g, E::Renomme(n)); });
    o.pose("Dissocier le groupe", E::Renomme(""));
}
unsafe fn lignes_appli(o: &mut Lignes, a: &Appli, groupes: &[String]) {
    o.pose(&a.nom, E::Nouvelle);
    o.trait_();
    if let Some(e) = &a.epingle {
        o.pose("Détacher de la barre", E::Epingle);
        o.sous_menu("Mettre dans un groupe", |o, s| {
            for g in groupes.iter().take(9) { o.dans(s, g, *g == e.groupe, E::Range(Some(g.clone()))); }
            if !groupes.is_empty() { let _ = AppendMenuW(s, MF_SEPARATOR, 0, None); }
            o.dans(s, "Nouveau groupe", false, E::Range(None));
        });
        if !e.groupe.is_empty() { o.pose("Sortir du groupe", E::Range(Some(String::new()))); }
    } else { o.pose("Épingler à la barre", E::Epingle); }
    if let Some(e) = a.epingle.clone().or_else(|| epingle_de(a)) {
        o.trait_();
        if admin_possible(&e) { o.pose("Exécuter en tant qu'administrateur", E::Sur(F::Admin, e.clone())); }
        if emplacement(&e).is_some() { o.pose("Ouvrir l'emplacement du fichier", E::Sur(F::Emplacement, e.clone())); }
        o.pose("Toutes les options de Windows…", E::Sur(F::Windows, e));
    }
    if a.fens.is_empty() { return; }
    o.trait_();
    o.pose(if a.fens.len() > 1 { "Fermer toutes les fenêtres" } else { "Fermer la fenêtre" }, E::Ferme);
}
unsafe fn lignes_barre(o: &mut Lignes, c: &Config) {
    o.pose("Gestionnaire des tâches", E::Gestionnaire);
    o.pose("Réglages…", E::Reglages);
    o.pose("Relire les réglages", E::Relit);
    o.trait_();
    o.coche("Île en haut de l'écran", c.ile, E::Regle(|c| &mut c.ile));
    if c.ile { o.coche("Garder l'île par-dessus une fenêtre agrandie", c.ile_agrandie, E::Regle(|c| &mut c.ile_agrandie)); }
    o.pose("Fonds d'écran animés…", E::Fonds);
    o.pose("Écran de veille…", E::Repos);
    o.coche("Îlots groupés au centre", c.centree, E::Regle(|c| &mut c.centree));
    o.trait_();
    o.pose("Lancer Claude Code", E::Claude);
    o.pose("Dossier des IA", E::DossierIa);
    o.pose("Brancher Claude Code", E::Branche);
    o.trait_();
    o.coche("Lancer au démarrage de Windows", au_demarrage(), E::Demarrage);
    o.pose("Désinstaller", E::Desinstalle);
    o.pose("Quitter et rendre la barre Windows", E::Quitte);
}
/// `h` : fenêtre d'où sort le menu. `z` : élément cliqué ; None ou un widget donne le menu général.
pub unsafe fn menu_contexte(h: HWND, z: Option<Zone>) {
    let Some((app, groupes, cfg)) = avec(|u| {
        u.fin_clavier();
        // sans cela, le menu au survol se rouvrirait par-dessus celui-ci
        u.quitte_pour_clic();
        let a = match &z { Some(Zone::Epinglee(c) | Zone::Ouverte(c)) => u.applis.appli(c).cloned(), _ => None };
        (a, u.applis.groupes(), u.cfg.clone())
    }) else { return };
    let Ok(m) = CreatePopupMenu() else { return };
    let mut o = Lignes { m, l: vec![] };
    let groupe = match &z { Some(Zone::Groupe(g)) => g.as_str(), _ => "" };
    if !groupe.is_empty() { lignes_groupe(&mut o, groupe); }
    else if let Some(a) = &app { lignes_appli(&mut o, a, &groupes); }
    else { lignes_barre(&mut o, &cfg); }
    if let Some(e) = choisie(h, o, TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_CENTERALIGN, 12) { fait(e, app.as_ref(), groupe, h); }
}
unsafe fn fait(e: Entree, a: Option<&Appli>, groupe: &str, h: HWND) {
    let cle = a.map(|a| a.cle.as_str()).unwrap_or("");
    let epingles = |f: &dyn Fn(&[config::Epingle]) -> Option<Vec<config::Epingle>>| {
        avec(|u| if let Some(l) = f(u.cfg.epingles.as_deref().unwrap_or_default()) { u.change(|c| c.epingles = Some(l)); });
    };
    match e {
        E::Nouvelle => nouvelle(cle),
        E::Epingle => epingles(&|l| {
            let mut l = l.to_vec();
            match l.iter().position(|e| cle_epingle(e) == cle) { Some(i) => { l.remove(i); } None => l.push(a.and_then(epingle_de)?) }
            Some(l)
        }),
        E::Range(g) => epingles(&|l| regroupe(l, cle, g.as_deref())),
        E::Renomme(n) => epingles(&|l| Some(renomme(l, groupe, n))),
        E::Ferme => for f in a.iter().flat_map(|a| &a.fens) { ferme_fenetre(f.h); },
        E::Gestionnaire => execute(Action::Gestionnaire),
        E::Reglages => montre_reglages(),
        E::Repos => montre_page_repos(),
        E::Relit => relit(),
        E::Claude => execute(Action::Terminal),
        E::DossierIa => lance(dossier().join("ia").display().to_string(), String::new()),
        E::Branche => {
            let (t, i) = match ia::branche_claude() { Ok(t) => (t, MB_ICONINFORMATION), Err(t) => (t, MB_ICONWARNING) };
            MessageBoxW(None, &hs(&t), w!("Îlots"), i | MB_SETFOREGROUND);
        }
        E::Fonds => { avec(|u| u.releves.lien.lance(GALERIE, &[])); }
        E::Regle(champ) => { avec(|u| u.bascule(|c| { let v = champ(c); *v = !*v; })); }
        E::Demarrage => { avec(|u| { u.cfg.demarrage = au_demarrage(); u.change(|c| c.demarrage = !c.demarrage); }); }
        E::Desinstalle => desinstalle(),
        E::Quitte => quitte(),
        E::Sur(f, e) => sur(f, e, h),
    }
}
unsafe fn desinstalle() {
    let t = w!("Désinstaller Îlots ? La barre Windows revient, et Îlots ne se lancera plus au démarrage.");
    if MessageBoxW(None, t, w!("Îlots"), MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND) != IDYES { return; }
    let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, DEMARRAGE, w!("Ilots"));
    ia::debranche_claude();
    retire_raccourci();
    ferme_tout(true);
    let t = w!("C’est fait. Tu peux supprimer le dossier qui va s’ouvrir, et celui des réglages (%APPDATA%\\Ilots) si tu veux tout effacer.");
    MessageBoxW(None, t, w!("Îlots"), MB_ICONINFORMATION | MB_SETFOREGROUND);
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.display().to_string())) {
        ShellExecuteW(None, None, &hs(&d), None, None, SW_SHOWNORMAL);
    }
    PostQuitMessage(0);
}
