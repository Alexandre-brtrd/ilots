//! Les fenêtres ouvertes, regroupées en applis, et ce qui identifie une appli.
pub mod epingles;
pub mod icones;
pub mod raccourcis;
use crate::systeme::{fenetres::*, image::*};
pub use {epingles::*, icones::*, raccourcis::*};
use windows::Win32::Foundation::HWND;
use std::collections::{HashMap, HashSet};
use std::time::Instant;
use crate::socle::{config::Epingle, formats::*};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Fen { pub h: isize, pub titre: String, pub exe: String, pub aumid: String, pub ecran: isize }
#[derive(Clone, Debug, PartialEq)]
pub struct Appli { pub cle: String, pub nom: String, pub epingle: Option<Epingle>, pub fens: Vec<Fen> }
impl Appli {
    /// Une épingle ou un fichier, sans regarder s'il est ouvert : pour en montrer l'icône.
    pub fn sans_fenetre(e: &Epingle) -> Appli { Appli { cle: cle_epingle(e), nom: e.nom.clone(), epingle: Some(e.clone()), fens: vec![] } }
}
/// Clé d'icône d'un fichier : une par type suffit, mais programmes et raccourcis ont chacun la leur.
pub fn cle_fichier(chemin: &str) -> String {
    let e = ext(chemin);
    if e.is_empty() || matches!(e.as_str(), "exe" | "lnk" | "ico" | "url" | "appref-ms") { chemin.to_lowercase() } else { format!("type:{e}") }
}
/// Programme d'une appli, sans extension : c'est sous ce nom que le mélangeur et la confidentialité de Windows la connaissent.
pub fn cle_son(a: &Appli) -> Option<String> {
    let exe = match a.fens.first() { Some(f) => &f.exe, None => &a.epingle.as_ref()?.exe };
    Some(radical(exe).to_lowercase()).filter(|c| !c.is_empty())
}

/// Ce que la barre sait des applis : épinglées, ouvertes, et laquelle est devant.
#[derive(Default)]
pub struct Applis {
    pub suivi: Suivi,
    /// Épinglées, dans l'ordre des réglages, puis ouvertes en plus.
    pub ep: Vec<Appli>, pub ouv: Vec<Appli>,
    /// Fenêtre de premier plan si elle appartient à l'une d'elles, sinon 0.
    pub actif: isize,
    /// Fenêtres, de la plus récemment utilisée à la plus ancienne.
    pub mru: Vec<isize>,
    /// Fenêtres qui réclament l'attention.
    pub clignote: HashSet<isize>,
    /// Fenêtres qu'on vient de fermer : masquées tout de suite, elles reviennent si l'appli a refusé.
    pub fermees: HashMap<isize, Instant>,
    /// Épingles dont le programme tourne, même sans fenêtre.
    pub tourne: HashSet<String>,
    chemins: HashMap<u32, String>,
}
impl Applis {
    pub fn toutes(&self) -> impl Iterator<Item = &Appli> { self.ep.iter().chain(&self.ouv) }
    pub fn appli(&self, cle: &str) -> Option<&Appli> { self.toutes().find(|a| a.cle == cle) }
    /// Celle à qui appartient cette fenêtre.
    pub fn de(&self, h: isize) -> Option<&Appli> { self.toutes().find(|a| a.fens.iter().any(|f| f.h == h)) }
    /// Appli ouverte, ou qui tourne sans fenêtre.
    pub fn vivante(&self, a: &Appli) -> bool { !a.fens.is_empty() || self.tourne.contains(&a.cle) }
    pub fn fens_de<'a>(&self, a: &'a Appli, ecran: isize, par_ecran: bool) -> Vec<&'a Fen> {
        a.fens.iter().filter(|f| !par_ecran || f.ecran == ecran).collect()
    }
    /// Rang d'utilisation d'une fenêtre ; 0 pour la dernière.
    pub fn rang(&self, h: isize) -> usize { self.mru.iter().position(|x| *x == h).unwrap_or(usize::MAX) }

    /// `devant` : fenêtre de premier plan. `a_nous` : c'est l'une des nôtres, on garde la précédente.
    pub unsafe fn maj(&mut self, ep: &[Epingle], devant: isize, a_nous: bool) {
        (self.ep, self.ouv) = self.suivi.applis(ep, &self.ouv);
        if !self.fermees.is_empty() {
            self.fermees.retain(|h, t| t.elapsed().as_millis() < 2500 && IsWindow(Some(hw(*h))).as_bool());
            for a in self.ep.iter_mut().chain(&mut self.ouv) { a.fens.retain(|f| !self.fermees.contains_key(&f.h)); }
            self.ouv.retain(|a| !a.fens.is_empty());
        }
        if self.de(devant).is_some() { self.actif = devant; } else if devant != 0 && !a_nous { self.actif = 0; }
        self.clignote.remove(&devant);
    }
    /// Cherche quelles épingles tournent parmi les programmes en cours.
    pub unsafe fn maj_tourne(&mut self, procs: &crate::systeme::processus::Procs) {
        // le chemin d'un programme ne change pas : on ne le lit qu'une fois
        let vus: HashSet<u32> = procs.iter().map(|p| p.0).collect();
        self.chemins.retain(|k, _| vus.contains(k));
        for p in procs {
            self.chemins.entry(p.0)
                .or_insert_with(|| crate::systeme::processus::chemin_exe(p.0).filter(|c| c.to_lowercase().contains("\\windowsapps\\")).unwrap_or_default());
        }
        let store: Vec<String> = self.chemins.values().filter(|c| !c.is_empty()).cloned().collect();
        let noms: HashSet<String> = procs.iter().map(|p| p.1.to_lowercase()).collect();
        self.tourne = self.ep.iter().filter(|a| a.epingle.as_ref().is_some_and(|e| {
            let n = e.exe.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
            // explorer.exe tourne toujours : pour lui, seule une fenêtre compte
            (!n.is_empty() && n != "explorer.exe" && noms.contains(&n)) || paquet_tourne(e, &store)
        })).map(|a| a.cle.clone()).collect();
    }
    /// Fenêtre passée au premier plan : elle devient la première de la liste.
    pub unsafe fn note_active(&mut self, h: HWND) {
        let r = GetAncestor(h, GA_ROOTOWNER);
        let h = if r.is_invalid() { h } else { r }.0 as isize;
        self.mru.retain(|x| *x != h);
        self.mru.insert(0, h);
        self.mru.truncate(80);
    }

    pub fn groupes(&self) -> Vec<String> {
        let mut v: Vec<String> = vec![];
        for e in self.ep.iter().filter_map(|a| a.epingle.as_ref()) { if !e.groupe.is_empty() && !v.contains(&e.groupe) { v.push(e.groupe.clone()); } }
        v
    }
    pub fn membres(&self, g: &str) -> Vec<Appli> { self.ep.iter().filter(|a| a.epingle.as_ref().is_some_and(|e| e.groupe == g)).cloned().collect() }
    /// Ce que montre la barre : chaque épingle seule, et chaque groupe en une seule case (clé « g:nom »).
    pub fn cases(&self) -> Vec<Appli> {
        let mut v: Vec<Appli> = vec![];
        for a in &self.ep {
            let g = a.epingle.as_ref().map(|e| e.groupe.clone()).unwrap_or_default();
            if g.is_empty() { v.push(a.clone()); continue; }
            let k = cle_groupe(&g);
            match v.iter_mut().find(|x| x.cle == k) {
                Some(x) => x.fens.extend(a.fens.iter().cloned()),
                None => v.push(Appli { cle: k, nom: g, epingle: None, fens: a.fens.clone() })
            }
        }
        v
    }
}

/// Garde en mémoire l'identité des fenêtres : elle ne change pas, inutile de la relire chaque fois.
#[derive(Default)]
pub struct Suivi { pub ident: HashMap<isize, (u32, String, String, Instant)>, pub noms: HashMap<String, String> }
impl Suivi {
    pub unsafe fn fenetres(&mut self) -> Vec<Fen> {
        let mut v = vec![];
        for h in toutes() {
            if !montrable(h) { continue; }
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid == std::process::id() { continue; }
            let k = h.0 as isize;
            if self.ident.get(&k).map(|i| i.0 != pid).unwrap_or(true) {
                let exe = crate::systeme::processus::chemin_exe(pid).unwrap_or_default();
                self.ident.insert(k, (pid, exe, aumid_fenetre(h), Instant::now()));
            // certaines applis web ne donnent leur identifiant qu'un instant après leur fenêtre
            } else if let Some(i) = self.ident.get_mut(&k).filter(|i| i.2.is_empty() && i.3.elapsed().as_secs() < 10) { i.2 = aumid_fenetre(h); }
            let i = &self.ident[&k];
            let mut b = [0u16; 512];
            let n = GetWindowTextW(h, &mut b);
            v.push(Fen {
                h: k, titre: String::from_utf16_lossy(&b[..n.max(0) as usize]), exe: i.1.clone(), aumid: i.2.clone(),
                ecran: MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST).0 as isize
            });
        }
        if self.ident.len() > 500 { self.ident.retain(|k, _| unsafe { IsWindow(Some(hw(*k))).as_bool() }); }
        // ordre stable, indépendant de la fenêtre active
        v.sort_by_key(|f| f.h);
        v
    }
    /// Épinglées d'abord, dans leur ordre, puis les autres par ordre d'apparition (`avant`).
    pub unsafe fn applis(&mut self, ep: &[Epingle], avant: &[Appli]) -> (Vec<Appli>, Vec<Appli>) {
        let mut e: Vec<Appli> = ep.iter().map(|p| Appli { cle: cle_epingle(p), nom: p.nom.clone(), epingle: Some(p.clone()), fens: vec![] }).collect();
        let mut o: Vec<Appli> = vec![];
        for f in self.fenetres() {
            if let Some(a) = e.iter_mut().find(|a| correspond(a.epingle.as_ref().unwrap(), &f)) { a.fens.push(f); continue; }
            let cle = if f.aumid.is_empty() { f.exe.to_lowercase() } else { f.aumid.to_lowercase() };
            match o.iter_mut().find(|a| a.cle == cle) {
                Some(a) => a.fens.push(f),
                None => { let nom = self.nom(&f); o.push(Appli { cle, nom, epingle: None, fens: vec![f] }) }
            }
        }
        let rang = |c: &str| avant.iter().position(|a| a.cle == c).unwrap_or(usize::MAX);
        o.sort_by_key(|a| rang(&a.cle));
        (e, o)
    }
    pub unsafe fn nom(&mut self, f: &Fen) -> String {
        let hote = f.exe.to_lowercase().ends_with("applicationframehost.exe");
        if hote || f.exe.is_empty() { return f.titre.clone(); }
        if let Some(n) = self.noms.get(&f.exe) { return n.clone(); }
        // la description se lit sur le disque : le nom du fichier en attendant, le vrai nom dès qu'il arrive
        static LUS: std::sync::Mutex<Option<HashMap<String, Option<String>>>> = std::sync::Mutex::new(None);
        let mut l = LUS.lock().unwrap();
        let l = l.get_or_insert_with(HashMap::new);
        match l.get(&f.exe) {
            Some(Some(n)) => { self.noms.insert(f.exe.clone(), n.clone()); return n.clone(); }
            Some(None) => {}
            None => {
                l.insert(f.exe.clone(), None);
                let e = f.exe.clone();
                std::thread::spawn(move || {
                    let n = unsafe { description(&e) }.unwrap_or_else(|| radical(&e));
                    if let Some(l) = LUS.lock().unwrap().as_mut() { l.insert(e, Some(n)); }
                });
            }
        }
        radical(&f.exe)
    }
}
pub fn cle_epingle(p: &Epingle) -> String {
    format!("ep:{}", if !p.chemin.is_empty() { &p.chemin } else if !p.aumid.is_empty() { &p.aumid } else { &p.exe }.to_lowercase())
}
/// « Claude_pzs8sxrjxfjjc!Claude » et « C:\\Program Files\\WindowsApps\\Claude_1.2_x64__pzs8sxrjxfjjc\\... » : même paquet du Store ?
pub fn meme_paquet(aumid: &str, exe: &str) -> bool {
    let Some((nom, h)) = aumid.split_once('!').and_then(|(f, _)| f.rsplit_once('_')) else { return false };
    let bas = exe.to_lowercase();
    let Some(d) = bas.split_once("\\windowsapps\\").and_then(|x| x.1.split('\\').next()) else { return false };
    d.starts_with(&format!("{}_", nom.to_lowercase())) && d.ends_with(&format!("_{}", h.to_lowercase()))
}
/// L'épingle (Store) correspond-elle à un programme en cours, d'après son chemin complet ?
pub fn paquet_tourne(p: &Epingle, chemins: &[String]) -> bool { p.aumid.contains('!') && chemins.iter().any(|c| meme_paquet(&p.aumid, c)) }
pub fn correspond(p: &Epingle, f: &Fen) -> bool {
    // un paquet peut contenir plusieurs applis : on ne s'y fie que si la fenêtre ne se dit pas être une autre appli du Store
    if !f.aumid.contains('!') && meme_paquet(&p.aumid, &f.exe) { return true; }
    if !p.aumid.is_empty() && !f.aumid.is_empty() {
        if p.aumid.eq_ignore_ascii_case(&f.aumid) { return true; }
        // une appli web de navigateur ou une appli du Store n'est pas son programme hôte
        if [&p.aumid, &f.aumid].iter().any(|a| a.contains('!') || a.contains("_crx_")) { return false; }
    }
    if p.exe.is_empty() || f.exe.is_empty() { return false; }
    if p.exe.contains('\\') { p.exe.eq_ignore_ascii_case(&f.exe) } else { p.exe.trim_end_matches(".exe").eq_ignore_ascii_case(&radical(&f.exe)) }
}
/// Épingle fabriquée à partir d'une appli ouverte.
pub fn epingle_de(a: &Appli) -> Option<Epingle> {
    let f = a.fens.first()?;
    // l'identifiant « AUMID » seul suffit pour les applis du Store ; ailleurs l'exe est plus sûr
    let store = f.aumid.contains('!');
    Some(Epingle {
        nom: a.nom.clone(), chemin: String::new(), exe: if store { String::new() } else { f.exe.clone() },
        aumid: if store { f.aumid.clone() } else { String::new() }, groupe: String::new()
    })
}
