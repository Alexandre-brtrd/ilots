//! Le lien entre une épingle et son programme : déplacé, on la raccroche ; désinstallé, on la retire.
use crate::applis::*;
use crate::socle::{config::Epingle, fichiers::journal, formats::hs};
use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::{IShellItem, SHCreateItemFromParsingName};

/// Une mise à jour retire parfois le programme un instant : on attend d'en être sûr.
const PATIENCE: Duration = Duration::from_secs(60);
/// Son raccourci est encore dans le menu Démarrer : sans doute une longue mise à jour.
const LONGUE: Duration = Duration::from_secs(600);

#[derive(Clone, PartialEq, Debug)]
pub enum Sort { Partie, Ailleurs(Epingle), Introuvable }
/// Épingles à vérifier. `cliquee` : clé de celle qu'on vient de cliquer, à juger tout de suite.
pub struct Demande { pub epingles: Vec<Epingle>, pub cliquee: Option<String> }
pub struct Liens { tx: Sender<Demande>, rx: Receiver<(String, Sort)> }
impl Liens {
    pub fn verifie(&self, d: Demande) { let _ = self.tx.send(d); }
    /// Ce qui a été trouvé depuis la dernière fois, par clé d'épingle.
    pub fn nouvelles(&self) -> Vec<(String, Sort)> { self.rx.try_iter().collect() }
}
pub fn demarre(reveil: impl Fn() + Send + 'static) -> Liens {
    let (tx, demandes) = channel::<Demande>();
    let (dit, rx) = channel();
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let mut depuis: HashMap<String, Instant> = HashMap::new();
        for d in demandes {
            let absentes: Vec<&Epingle> = d.epingles.iter().filter(|e| !present(e)).collect();
            depuis.retain(|k, _| absentes.iter().any(|e| &cle_epingle(e) == k));
            if absentes.is_empty() { continue; }
            // le menu Démarrer ne répond pas : rien n'est sûr
            let cat = catalogue();
            if cat.is_empty() { continue; }
            let mut dit_un = false;
            for e in absentes {
                let k = cle_epingle(e);
                let t = depuis.entry(k.clone()).or_insert_with(Instant::now).elapsed();
                let Some(s) = juge(e, &d.epingles, &cat, &|x| present(x), t, d.cliquee.as_ref() == Some(&k)) else { continue };
                if s != Sort::Introuvable { journal(&format!("épingle {} ({}) : {s:?}", e.nom, cible(e))); depuis.remove(&k); }
                dit_un |= dit.send((k, s)).is_ok();
            }
            if dit_un { reveil(); }
        }
    });
    Liens { tx, rx }
}
unsafe fn present(e: &Epingle) -> bool {
    // une appli web dépend de son navigateur, qui peut rester sans elle
    if e.aumid.contains("_crx_") { return true; }
    if e.exe.contains('\\') { return !manque(&e.exe); }
    if !e.chemin.is_empty() {
        return !manque(&e.chemin) && cible_raccourci(&hs(&e.chemin)).is_none_or(|c| !manque(&c));
    }
    e.aumid.is_empty() || SHCreateItemFromParsingName::<_, _, IShellItem>(&hs(&cible(e)), None).is_ok()
}
/// Même programme, dans un dossier de version voisin : `…\app-1.0\x.exe` et `…\app-1.1\x.exe`.
fn voisins(a: &str, b: &str) -> bool {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (a, b) = (Path::new(&a), Path::new(&b));
    let d = |p: &Path| p.parent().and_then(Path::parent).filter(|d| d.components().count() > 3).map(Path::to_path_buf);
    a.file_name().is_some() && a.file_name() == b.file_name() && d(a).is_some() && d(a) == d(b)
}
/// `t` : depuis quand elle manque. None : il est trop tôt pour le dire.
fn juge(e: &Epingle, toutes: &[Epingle], cat: &[Epingle], la: &dyn Fn(&Epingle) -> bool, t: Duration, cliquee: bool) -> Option<Sort> {
    let memes: Vec<&Epingle> = cat.iter().filter(|c| meme_appli(c, e) || c.nom.eq_ignore_ascii_case(&e.nom) || voisins(&c.exe, &e.exe)).collect();
    if let Some(c) = memes.iter().find(|c| la(c)) {
        // déjà dans la barre sous sa nouvelle forme
        if toutes.iter().any(|x| x != e && meme_appli(x, c)) { return Some(Sort::Partie); }
        return Some(Sort::Ailleurs(Epingle { nom: e.nom.clone(), groupe: e.groupe.clone(), chemin: String::new(), ..(*c).clone() }));
    }
    let assez = if memes.is_empty() { cliquee || t >= PATIENCE } else { t >= LONGUE };
    if assez { Some(Sort::Partie) } else { cliquee.then_some(Sort::Introuvable) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn e(nom: &str, exe: &str, aumid: &str) -> Epingle { Epingle { nom: nom.into(), exe: exe.into(), aumid: aumid.into(), ..Default::default() } }
    #[test]
    fn jugement() {
        let (s, m) = (Duration::from_secs, |x: &Epingle| !x.exe.contains("mort"));
        let a = Epingle { groupe: "Musique".into(), chemin: "C:\\x.lnk".into(), ..e("Spotifast", "C:\\mort\\spotifast.exe", "") };
        let autre = e("Mystify", "C:\\m\\Mystify.exe", "");
        // désinstallée : une minute de patience, ou un clic
        assert_eq!(juge(&a, &[a.clone()], &[autre.clone()], &m, s(5), false), None);
        assert_eq!(juge(&a, &[a.clone()], &[autre.clone()], &m, s(61), false), Some(Sort::Partie));
        assert_eq!(juge(&a, &[a.clone()], &[autre], &m, s(0), true), Some(Sort::Partie));
        // son raccourci reste : mise à jour probable
        assert_eq!(juge(&a, &[a.clone()], &[a.clone()], &m, s(61), false), None);
        assert_eq!(juge(&a, &[a.clone()], &[a.clone()], &m, s(61), true), Some(Sort::Introuvable));
        assert_eq!(juge(&a, &[a.clone()], &[a.clone()], &m, s(601), false), Some(Sort::Partie));
        // réinstallée ailleurs : raccrochée, dans son groupe
        let n = e("Spotifast", "D:\\neuf\\spotifast.exe", "Spotifast.App");
        let Some(Sort::Ailleurs(x)) = juge(&a, &[a.clone()], &[n.clone()], &m, s(0), false) else { panic!() };
        assert!(x.exe == n.exe && x.groupe == "Musique" && x.chemin.is_empty());
        assert_eq!(juge(&a, &[a.clone(), n.clone()], &[n], &m, s(0), false), Some(Sort::Partie));
    }
    #[test]
    fn dossiers_de_version() {
        assert!(voisins("C:\\Users\\a\\Local\\Discord\\app-1\\Discord.exe", "c:\\users\\a\\local\\discord\\app-2\\discord.exe"));
        assert!(!voisins("C:\\Jeux\\A\\launcher.exe", "C:\\Jeux\\B\\launcher.exe") && !voisins("", ""));
    }
}
