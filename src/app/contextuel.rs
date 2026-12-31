//! Menu du clic droit sur la barre et sur l'île. Chaque ligne porte son effet : libellé et action ne peuvent pas diverger.
use super::{aiguillage::*, *};
use crate::socle::{fichiers::dossier, formats::hs};
use crate::systeme::{fenetres::*, installation::*, nos_fenetres::*, processus::lance};
use crate::applis::{cle_epingle, epingle_de, regroupe, renomme, Appli};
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
    Gestionnaire, Reglages, Relit, Claude, DossierIa, Branche, Fonds,
    /// Bascule un réglage.
    Regle(fn(&mut Config) -> &mut bool),
    Demarrage, Desinstalle, Quitte,
}
use Entree as E;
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
    let p = souris();
    let _ = SetForegroundWindow(h);
    let r = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_CENTERALIGN, p.x, p.y - 12, None, h, None).0;
    // sans ce message, un menu suivant se refermerait tout seul
    let _ = PostMessageW(Some(h), WM_NULL, WPARAM(0), LPARAM(0));
    let _ = DestroyMenu(m);
    if r > 0 && r as usize <= o.l.len() { fait(o.l.swap_remove(r as usize - 1), app.as_ref(), groupe); }
}
unsafe fn fait(e: Entree, a: Option<&Appli>, groupe: &str) {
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
