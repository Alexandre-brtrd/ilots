//! Galerie des fonds animés : choisir, déposer des fichiers, régler. Vit dans le processus des fonds.
use crate::catalogue::{self, Item, Ordre, Source};
use crate::config;
use crate::fond::*;
use crate::gfx::*;
use crate::util::*;
use std::cell::RefCell;
use std::collections::HashMap;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const L: f32 = 1000.0;
const H: f32 = 704.0;
const O: f32 = 18.0;
const COL: usize = 3;
const CASE: (f32, f32) = (212.0, 119.0);
const PAS: f32 = 156.0;
const HAUT: f32 = 64.0;
const BAS: f32 = 566.0;
#[derive(Clone, PartialEq, Debug)]
enum Q { Ferme, Reduit, Allume, Ajoute, Prend(String), Retire(String), Effet(u8), Cadre(&'static str), Teinte(usize), Curseur(u8), Images(u32), Agrandie(bool), Batterie(u8), Rotation(u32), Ecran(Option<String>), Defaut, Souris(bool),
    Onglet(u8), Trouve(Box<Item>), Source(Source), Cherche, Suite, Champ, Site(&'static str), Relit, Garde(String), Ignore(String), AsciiS(u32), Genre(u8) }
struct Galerie { h: HWND, g: Gfx, s: Option<Surface>, ech: f32, x: i32, y: i32, defile: f32, souris: (f32, f32), z: Vec<(R, Q)>, tire: Option<(u8, R)>, vig: HashMap<String, Option<Img>>, ecran: Option<String>, essayees: Vec<String>, dehors: bool, onglet: u8, /// Ma galerie : genre montré (0 tout), et texte cherché.
    genre: u8, texte: String }
thread_local! { static GA: RefCell<Option<Galerie>> = const { RefCell::new(None) }; }
fn avec<T>(f: impl FnOnce(&mut Galerie) -> T) -> Option<T> { GA.with(|g| g.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f))) }

/// Fonds trouvés ailleurs. Rien ne démarre avant la première ouverture de la galerie.
static CAT: std::sync::OnceLock<(catalogue::Partage, std::sync::Mutex<std::sync::mpsc::Sender<Ordre>>)> = std::sync::OnceLock::new();
fn cat() -> &'static catalogue::Partage { &CAT.get_or_init(|| { let (p, t) = catalogue::demarre(); (p, std::sync::Mutex::new(t)) }).0 }
fn commande(o: Ordre) { cat(); if let Some(c) = CAT.get() { let _ = c.1.lock().unwrap().send(o); } }
pub fn finis() -> Vec<(String, String, String, Option<Img>)> { CAT.get().map(|c| std::mem::take(&mut c.0.lock().unwrap().finis)).unwrap_or_default() }
pub fn ouverte() -> bool { GA.with(|g| g.try_borrow().map(|g| g.is_some()).unwrap_or(true)) }
unsafe fn devant(h: HWND) {
    if SetForegroundWindow(h).as_bool() && GetForegroundWindow() == h { return; }
    // Windows refuse parfois : elle passe au moins par-dessus les autres
    for z in [HWND_TOPMOST, HWND_NOTOPMOST] { let _ = SetWindowPos(h, Some(z), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW); }
}
pub unsafe fn ouvre() {
    if let Some(h) = avec(|g| g.h) { let _ = ShowWindow(h, SW_RESTORE); devant(h); return; }
    cat();
    catalogue::VEILLE.store(true, std::sync::atomic::Ordering::Relaxed);
    let Ok(g) = Gfx::new(&config::lit().0.police) else { return };
    let hi = GetModuleHandleW(None).unwrap();
    let Ok(h) = CreateWindowExW(WS_EX_LAYERED | WS_EX_APPWINDOW | WS_EX_ACCEPTFILES, w!("IlotsGalerie"), w!("Fonds animés"), WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU, 0, 0, 0, 0, None, None, Some(hi.into()), None) else { return };
    let mut p = POINT::default();
    let _ = GetCursorPos(&mut p);
    let m = MonitorFromPoint(p, MONITOR_DEFAULTTOPRIMARY);
    let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(m, &mut i);
    let (mut dx, mut dy) = (96, 96);
    let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    let r = i.rcWork;
    let ech = (dx as f32 / 96.0).min((r.bottom - r.top) as f32 / (H + 2.0 * O)).min((r.right - r.left) as f32 / (L + 2.0 * O));
    let (w, k) = (((L + 2.0 * O) * ech) as i32, ((H + 2.0 * O) * ech) as i32);
    let s = Surface::new(h, w, k);
    GA.with(|x| *x.borrow_mut() = Some(Galerie { h, g, s: Some(s), ech, x: r.left + (r.right - r.left - w) / 2, y: r.top + (r.bottom - r.top - k) / 2, defile: 0.0, souris: (-1.0, -1.0), z: vec![], tire: None, vig: HashMap::new(), ecran: None, essayees: vec![], dehors: true, onglet: 0, genre: 0, texte: String::new() }));
    rafraichit();
    let _ = ShowWindow(h, SW_SHOW);
    devant(h);
}
pub unsafe fn rafraichit() { atelier(|a| avec(|g| g.dessine(a))); }
/// Une vignette à la fois, entre deux images du fond.
pub unsafe fn travaille() {
    if !ouverte() { return; }
    let fait = atelier(|a| avec(|g| {
        let f = a.b.liste.iter().find(|f| !g.essayees.contains(&f.chemin) && g.vig.get(&f.chemin).map(|v| v.is_none()).unwrap_or(true)).cloned();
        let Some(f) = f else { return false };
        g.essayees.push(f.chemin.clone());
        a.m.fabrique_vignette(&f);
        g.vig.remove(&f.chemin);
        true
    })).flatten().unwrap_or(false);
    if fait { rafraichit(); }
}
fn arrondie(mut i: Img, ray: f32) -> Img {
    let (w, h) = (i.w as f32, i.h as f32);
    for (n, p) in i.px.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((n as u32 % i.w) as f32 + 0.5, (n as u32 / i.w) as f32 + 0.5);
        let b = |a: f32, l: f32| (ray - a).max(a - (l - ray)).max(0.0);
        let k = (ray + 0.5 - b(x, w).hypot(b(y, h))).clamp(0.0, 1.0);
        if k < 1.0 { for q in p { *q = (*q as f32 * k) as u8; } }
    }
    i
}
impl Galerie {
    fn sur(&self, r: &R) -> bool { r.has(self.souris.0, self.souris.1) }
    unsafe fn puce(&mut self, r: R, t: &str, on: bool, q: Q) {
        let s = self.sur(&r);
        self.g.rr(r, r.h / 2.0, bl(match (on, s) { (true, true) => 1.0, (true, false) => 0.92, (false, true) => 0.22, _ => 0.10 }));
        self.g.txt(t, r, 11.5, 600, Al::C, if on { gris(0.04, 1.0) } else { bl(0.9) });
        self.z.push((r, q));
    }
    unsafe fn rang(&mut self, x: f32, y: f32, titre: &str, larg: f32, l: Vec<(String, bool, Q)>) {
        self.g.txt(titre, R::new(x, y, larg, 18.0), 11.0, 600, Al::G, bl(0.5));
        let n = l.len() as f32;
        let c = (larg - (n - 1.0) * 5.0) / n;
        for (i, (t, on, q)) in l.into_iter().enumerate() { self.puce(R::new(x + i as f32 * (c + 5.0), y + 21.0, c, 27.0), &t, on, q); }
    }
    unsafe fn curseur(&mut self, x: f32, y: f32, larg: f32, titre: &str, v: f32, texte: &str, n: u8) {
        self.g.txt(titre, R::new(x, y, larg, 16.0), 11.5, 500, Al::G, bl(0.75));
        self.g.txt(texte, R::new(x, y, larg, 16.0), 11.5, 600, Al::D, bl(0.9));
        let r = R::new(x, y + 16.0, larg, 18.0);
        let s = self.sur(&r) || self.tire.as_ref().map(|t| t.0 == n).unwrap_or(false);
        crate::ui::glissiere(&self.g, r, v, s, true);
        self.z.push((r, Q::Curseur(n)));
    }
    unsafe fn dessine(&mut self, a: &Atelier) {
        let Some(mut s) = self.s.take() else { return };
        if IsIconic(self.h).as_bool() { self.s = Some(s); return; }
        self.g.debut(&s, self.ech);
        self.z.clear();
        let r = R::new(O, O, L, H);
        for k in 1..=6 { let k = k as f32; self.g.rr(R::new(r.x - k * 2.0, r.y - k, r.w + k * 4.0, r.h + k * 3.2), 20.0 + k * 2.0, gris(0.0, 0.045)); }
        self.g.rr(r, 20.0, gris(0.045, 1.0));
        self.g.bord(r.inset(0.5), 19.5, bl(0.13), 1.0);
        // en-tête
        self.g.txt("Fonds animés", R::new(r.x + 24.0, r.y + 16.0, 200.0, 30.0), 18.0, 650, Al::G, bl(0.98));
        let etat = if !a.actif { "Éteint".into() } else { match a.pause { 1 => "En pause : une fenêtre couvre l'écran".into(), 2 => "En pause : économie de batterie".into(), 3 => "En pause : session verrouillée".to_string(), _ => format!("Actif · {} images/s", a.ips) } };
        self.g.txt(&etat, R::new(r.right() - 440.0, r.y + 18.0, 270.0, 28.0), 12.0, 500, Al::D, bl(0.5));
        for (k, n) in ["Ma galerie", "Workshop", "En ligne"].into_iter().enumerate() { self.puce(R::new(r.x + 160.0 + k as f32 * 100.0, r.y + 18.0, 94.0, 28.0), n, self.onglet == k as u8, Q::Onglet(k as u8)); }
        let i = R::new(r.right() - 156.0, r.y + 20.0, 46.0, 24.0);
        self.g.rr(i, 12.0, bl(if a.actif { 0.94 } else { 0.18 }));
        self.g.rond(if a.actif { i.right() - 12.0 } else { i.x + 12.0 }, i.cy(), 8.5, if a.actif { gris(0.05, 1.0) } else { bl(0.9) });
        self.z.push((i, Q::Allume));
        for (k, q) in [(0, Q::Reduit), (1, Q::Ferme)] {
            let c = R::new(r.right() - 88.0 + k as f32 * 36.0, r.y + 16.0, 32.0, 32.0);
            if self.sur(&c) { self.g.rr(c, 10.0, bl(0.14)); }
            let (x, y, d) = (c.cx(), c.cy(), 5.0);
            if k == 0 { self.g.trait_((x - d, y), (x + d, y), bl(0.85), 1.5); } else { self.g.trait_((x - d, y - d), (x + d, y + d), bl(0.85), 1.5); self.g.trait_((x - d, y + d), (x + d, y - d), bl(0.85), 1.5); }
            self.z.push((c, q));
        }
        let cote = R::new(r.x + 708.0, r.y + HAUT, 268.0, BAS - HAUT);
        if self.onglet == 0 { self.grille(r, a); self.reglages(cote, a); } else { self.vitrine(r, a); self.guide(cote); }
        self.arrivee(r);
        self.g.trait_((r.x + 24.0, r.y + BAS), (r.right() - 24.0, r.y + BAS), bl(0.09), 1.0);
        self.bas(R::new(r.x + 24.0, r.y + BAS + 10.0, r.w - 48.0, H - BAS - 20.0), a);
        self.g.fin(&mut s);
        let mut w = RECT::default();
        let _ = GetWindowRect(self.h, &mut w);
        if !self.dehors && w.right > w.left { self.x = w.left; self.y = w.top; }
        self.dehors = false;
        s.montre(self.x, self.y, 255);
        self.s = Some(s);
    }
    unsafe fn grille(&mut self, r: R, a: &Atelier) {
        // filtres, et recherche en tapant directement
        let genre = |f: &Fond| if f.ascii().is_some() { 1 } else if f.scene().is_some() { 2 } else if VIDEOS.contains(&f.chemin.rsplit('.').next().unwrap_or("").to_lowercase().as_str()) { 3 } else { 4 };
        for (k, t) in ["Tout", "ASCII", "Réactifs", "Vidéos", "Images"].into_iter().enumerate() { self.puce(R::new(r.x + 24.0 + k as f32 * 78.0, r.y + HAUT + 2.0, 72.0, 27.0), t, self.genre == k as u8, Q::Genre(k as u8)); }
        let c = R::new(r.x + 24.0 + 5.0 * 78.0 + 6.0, r.y + HAUT + 2.0, 676.0 - 5.0 * 78.0 - 22.0, 27.0);
        self.g.rr(c, 13.5, bl(if self.texte.is_empty() { 0.05 } else { 0.14 }));
        let t = if self.texte.is_empty() { "Tape pour chercher".to_string() } else { self.texte.clone() };
        self.g.txt(&t, R::new(c.x + 13.0, c.y, c.w - 24.0, c.h), 11.5, 500, Al::G, bl(if self.texte.is_empty() { 0.4 } else { 0.95 }));
        let cherche = sans_accent(&self.texte);
        let vus: Vec<usize> = a.b.liste.iter().enumerate().filter(|(_, f)| (self.genre == 0 || genre(f) == self.genre) && (cherche.is_empty() || sans_accent(&f.nom).contains(&cherche))).map(|x| x.0).collect();
        const FILTRE: f32 = 36.0;
        let n = vus.len() + 1;
        let lignes = n.div_ceil(COL) as f32;
        let place = BAS - HAUT - 8.0 - FILTRE;
        self.defile = self.defile.clamp(0.0, (lignes * PAS - place).max(0.0));
        let vue = R::new(r.x + 20.0, r.y + HAUT + FILTRE, 676.0, place);
        self.g.rogne(vue);
        let choix = match &self.ecran { Some(e) => a.chemin_pour(e), None => a.b.choix.clone() };
        for k in 0..n {
            let c = R::new(r.x + 24.0 + (k % COL) as f32 * (CASE.0 + 11.0), r.y + HAUT + FILTRE + 3.0 + (k / COL) as f32 * PAS - self.defile, CASE.0, CASE.1);
            if c.bottom() + 30.0 < vue.y || c.y > vue.bottom() { continue; }
            // la partie visible seule répond à la souris
            let (y0, y1) = (c.y.max(vue.y), (c.bottom() + 26.0).min(vue.bottom()));
            let zone = R::new(c.x, y0, c.w, y1 - y0);
            let s = self.sur(&zone);
            if k == 0 {
                self.g.rr(c, 14.0, bl(if s { 0.12 } else { 0.05 }));
                self.g.bord(c.inset(0.75), 13.5, bl(if s { 0.5 } else { 0.22 }), 1.4);
                let (x, y) = (c.cx(), c.cy() - 12.0);
                self.g.trait_((x - 9.0, y), (x + 9.0, y), bl(0.9), 2.0); self.g.trait_((x, y - 9.0), (x, y + 9.0), bl(0.9), 2.0);
                self.g.txt("Dépose tes fichiers ici", R::new(c.x, c.cy() + 6.0, c.w, 20.0), 12.0, 600, Al::C, bl(0.9));
                self.g.txt("vidéo, GIF, image, dossier", R::new(c.x, c.cy() + 23.0, c.w, 18.0), 10.5, 500, Al::C, bl(0.45));
                self.z.push((zone, Q::Ajoute));
                continue;
            }
            let f = &a.b.liste[vus[k - 1]];
            let v = self.vig.entry(f.chemin.clone()).or_insert_with(|| vignette(&f.chemin).map(|i| arrondie(i, 20.0)));
            match v { Some(i) => { let c0 = graine_px(f.chemin.as_bytes()) ^ 0x51; self.g.image(c0, i, c, if f.erreur.is_empty() { 1.0 } else { 0.35 }); } None => self.g.rr(c, 13.0, bl(0.07)) }
            let on = f.chemin == choix;
            if on { self.g.bord(c.inset(-2.0), 15.0, bl(0.98), 2.4); } else if s { self.g.bord(c.inset(0.5), 13.0, bl(0.45), 1.2); }
            self.g.txt(&f.nom, R::new(c.x + 2.0, c.bottom() + 5.0, c.w - 60.0, 20.0), 12.0, if on { 650 } else { 500 }, Al::G, bl(if on { 1.0 } else { 0.8 }));
            let genre = if !f.erreur.is_empty() { "illisible" } else if f.ascii().is_some() { "ascii" } else if f.scene().is_some() { "réactif" } else { f.chemin.rsplit('.').next().unwrap_or("") };
            self.g.txt(&genre.to_lowercase(), R::new(c.right() - 62.0, c.bottom() + 5.0, 60.0, 20.0), 10.5, 500, Al::D, bl(0.42));
            self.z.push((zone, Q::Prend(f.chemin.clone())));
            if s && f.scene().is_none() {
                let x = R::new(c.right() - 32.0, c.y + 7.0, 25.0, 25.0);
                if x.y > vue.y { self.g.rond(x.cx(), x.cy(), 12.0, gris(0.0, if self.sur(&x) { 0.95 } else { 0.65 })); let (q, t, d) = (x.cx(), x.cy(), 4.0); self.g.trait_((q - d, t - d), (q + d, t + d), bl(0.95), 1.5); self.g.trait_((q - d, t + d), (q + d, t - d), bl(0.95), 1.5); self.z.push((x, Q::Retire(f.chemin.clone()))); }
            }
        }
        self.g.derogne();
        if lignes * PAS > place { let t = lignes * PAS; self.g.rr(R::new(r.x + 698.0, vue.y + place * self.defile / t, 3.0, place * place / t), 1.5, bl(0.25)); }
    }
    /// Workshop ou banques en ligne : mêmes cases que la galerie.
    unsafe fn vitrine(&mut self, r: R, a: &Atelier) {
        let ligne = self.onglet == 2;
        let (l, cours, suite, occupe, erreur, texte, lu, steam) = { let e = cat().lock().unwrap(); (if ligne { e.res.clone() } else { e.workshop.clone() }, e.cours.clone(), e.suite && ligne, e.occupe && ligne, e.erreur.clone().filter(|_| ligne), e.texte.clone(), e.lu, e.steam) };
        let mut haut = HAUT;
        if ligne {
            let c = R::new(r.x + 24.0, r.y + HAUT + 2.0, 552.0, 36.0);
            self.g.rr(c, 12.0, bl(0.10));
            self.g.bord(c.inset(0.5), 11.5, bl(0.22), 1.0);
            self.g.txt(if texte.is_empty() { "Chercher (en anglais de préférence) : ocean, storm, aurora, city night…" } else { &texte }, R::new(c.x + 14.0, c.y, c.w - 28.0, c.h), 13.0, 500, Al::G, bl(if texte.is_empty() { 0.4 } else { 0.97 }));
            let x = if texte.is_empty() { 0.0 } else { self.g.largeur(&texte, 13.0, 500).min(c.w - 30.0) + 1.0 };
            self.g.rr(R::new(c.x + 13.0 + x, c.y + 10.0, 1.5, 16.0), 0.7, bl(0.8));
            self.z.push((c, Q::Champ));
            self.puce(R::new(c.right() + 9.0, c.y, 97.0, 36.0), "Chercher", !texte.is_empty(), Q::Cherche);
            haut += 48.0;
        }
        let place = BAS - haut - 8.0;
        let n = l.len() + suite as usize;
        if n == 0 {
            let t = if occupe || (!ligne && !lu) { "Recherche…".into() } else if let Some(e) = erreur { e } else if ligne { "Écris un mot et appuie sur Entrée".into() } else if !steam { "Wallpaper Engine n'est pas installé sur ce PC".to_string() } else { "Aucun fond vidéo parmi tes abonnements".into() };
            self.g.txt(&t, R::new(r.x + 24.0, r.y + haut + 120.0, 660.0, 40.0), 13.5, 500, Al::C, bl(0.6));
            return;
        }
        if let Some(e) = erreur { self.g.txt(&e, R::new(r.x + 24.0, r.y + BAS - 26.0, 660.0, 18.0), 11.5, 600, Al::G, bl(0.8)); }
        let lignes = n.div_ceil(COL) as f32;
        self.defile = self.defile.clamp(0.0, (lignes * PAS - place).max(0.0));
        let vue = R::new(r.x + 20.0, r.y + haut, 676.0, place);
        self.g.rogne(vue);
        for k in 0..n {
            let c = R::new(r.x + 24.0 + (k % COL) as f32 * (CASE.0 + 11.0), r.y + haut + 3.0 + (k / COL) as f32 * PAS - self.defile, CASE.0, CASE.1);
            if c.bottom() + 30.0 < vue.y || c.y > vue.bottom() { continue; }
            let (y0, y1) = (c.y.max(vue.y), (c.bottom() + 26.0).min(vue.bottom()));
            let zone = R::new(c.x, y0, c.w, y1 - y0);
            let s = self.sur(&zone);
            if k == l.len() {
                self.g.rr(c, 14.0, bl(if s { 0.12 } else { 0.05 }));
                self.g.txt(if occupe { "Recherche…" } else { "Voir la suite" }, c, 13.0, 600, Al::C, bl(0.9));
                self.z.push((zone, Q::Suite));
                continue;
            }
            let i = &l[k];
            let v = { let e = cat().lock().unwrap(); e.vig.get(&i.id).cloned() };
            let cle = graine_px(i.id.as_bytes()) ^ 0xA7;
            match v { Some(v) => self.g.image_ou(cle, || arrondie(v, 20.0), c, 1.0), None => self.g.rr(c, 13.0, bl(0.07)) }
            // déjà dans la galerie, ou en train d'arriver
            let pris = a.b.liste.iter().any(|f| f.chemin == i.fichier || (!i.credit.is_empty() && f.credit == i.credit && f.nom == i.titre));
            if let Some(p) = cours.get(&i.id) {
                self.g.rr(c, 13.0, gris(0.0, 0.55));
                let b = R::new(c.x + 26.0, c.cy() - 3.0, c.w - 52.0, 6.0);
                self.g.rr(b, 3.0, bl(0.25)); self.g.rr(R::new(b.x, b.y, (b.w * p).max(6.0), 6.0), 3.0, bl(0.98));
            } else if s { self.g.bord(c.inset(0.5), 13.0, bl(0.6), 1.4); }
            self.g.txt(&i.titre, R::new(c.x + 2.0, c.bottom() + 5.0, c.w - 66.0, 20.0), 12.0, 500, Al::G, bl(0.85));
            self.g.txt(if pris { "ajouté" } else { &i.detail }, R::new(c.right() - 68.0, c.bottom() + 5.0, 66.0, 20.0), 10.5, if pris { 650 } else { 500 }, Al::D, bl(if pris { 0.85 } else { 0.42 }));
            self.z.push((zone, Q::Trouve(Box::new(i.clone()))));
        }
        self.g.derogne();
        if lignes * PAS > place { let t = lignes * PAS; self.g.rr(R::new(r.x + 698.0, vue.y + place * self.defile / t, 3.0, place * place / t), 1.5, bl(0.25)); }
    }
    /// Colonne de droite des deux onglets : d'où viennent les fonds, et où en trouver d'autres.
    unsafe fn guide(&mut self, r: R) {
        let mut y = r.y;
        let mut dit = |u: &mut Galerie, t: &str, gros: bool| { u.g.txt(t, R::new(r.x, y, r.w, 20.0), if gros { 14.5 } else { 11.5 }, if gros { 650 } else { 500 }, Al::G, bl(if gros { 0.97 } else { 0.6 })); y += if gros { 28.0 } else { 18.0 }; };
        if self.onglet == 1 {
            let (n, autres) = { let e = cat().lock().unwrap(); (e.workshop.len(), e.autres) };
            dit(self, "Tes fonds du Workshop", true);
            dit(self, &format!("{n} lisible{} ici, sans Wallpaper Engine.", if n > 1 { "s" } else { "" }), false);
            if autres > 0 { dit(self, &format!("{autres} autre{} : scènes, web ou applis,", if autres > 1 { "s" } else { "" }), false); dit(self, "que seul Wallpaper Engine sait afficher.", false); }
            dit(self, "", false);
            dit(self, "Abonne-toi à un fond de type « Video » :", false);
            dit(self, "une fois téléchargé par Steam, il apparaît ici.", false);
            y += 12.0;
            self.puce(R::new(r.x, y, r.w, 32.0), "Parcourir le Workshop dans Steam", false, Q::Site("steam://openurl/https://steamcommunity.com/workshop/browse/?appid=431960&requiredtags%5B%5D=Video"));
            self.puce(R::new(r.x, y + 40.0, r.w, 32.0), "Actualiser", false, Q::Relit);
        } else {
            let s = cat().lock().unwrap().source;
            dit(self, "Banques libres", true);
            let w = (r.w - 10.0) / 3.0;
            for (k, (n, v)) in [("NASA", Source::Nasa), ("Wikimedia", Source::Wikimedia), ("Wallhaven", Source::Wallhaven)].into_iter().enumerate() { self.puce(R::new(r.x + k as f32 * (w + 5.0), y, w, 28.0), n, s == v, Q::Source(v)); }
            y += 38.0;
            let mut dit = |u: &mut Galerie, t: &str, gros: bool| { u.g.txt(t, R::new(r.x, y, r.w, 20.0), if gros { 14.5 } else { 11.5 }, if gros { 650 } else { 500 }, Al::G, bl(if gros { 0.97 } else { 0.6 })); y += if gros { 28.0 } else { 18.0 }; };
            for t in match s { Source::Nasa => ["Vidéos de l'espace et de la Terre,", "dans le domaine public."], Source::Wikimedia => ["Vidéos sous licence libre. L'auteur est", "gardé avec le fond."], Source::Wallhaven => ["Images fixes, à animer avec les effets", "de souris. Usage personnel."] } { dit(self, t, false); }
            dit(self, "", false);
            dit(self, "Sites de la communauté", true);
            dit(self, "Ils s'ouvrent dans ton navigateur. Laisse", false);
            dit(self, "la galerie ouverte : une vidéo téléchargée", false);
            dit(self, "te sera proposée ici.", false);
            y += 8.0;
            for (k, (n, u)) in [("MoeWalls", "https://moewalls.com"), ("MotionBGs", "https://motionbgs.com"), ("DesktopHut", "https://www.desktophut.com")].into_iter().enumerate() { self.puce(R::new(r.x + k as f32 * (w + 5.0), y, w, 30.0), n, false, Q::Site(u)); }
            y += 42.0;
            let mut dit = |u: &mut Galerie, t: &str| { u.g.txt(t, R::new(r.x, y, r.w, 18.0), 10.5, 500, Al::G, bl(0.42)); y += 16.0; };
            dit(self, "Beaucoup reprennent des animes ou des jeux :");
            dit(self, "pour toi seulement. Attention aux publicités.");
        }
    }
    /// Une vidéo vient d'arriver dans Téléchargements.
    unsafe fn arrivee(&mut self, r: R) {
        let Some(f) = cat().lock().unwrap().recus.first().cloned() else { return };
        let c = R::new(r.x + 24.0, r.y + BAS - 58.0, 660.0, 46.0);
        self.g.rr(c, 14.0, gris(0.16, 1.0));
        self.g.bord(c.inset(0.5), 13.5, bl(0.3), 1.0);
        self.z.push((c, Q::Champ));
        let n = std::path::Path::new(&f).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        self.g.txt(&format!("Téléchargé : {n}"), R::new(c.x + 16.0, c.y, c.w - 250.0, c.h), 12.5, 600, Al::G, bl(0.95));
        self.puce(R::new(c.right() - 222.0, c.y + 8.0, 120.0, 30.0), "Mettre en fond", true, Q::Garde(f.clone()));
        self.puce(R::new(c.right() - 96.0, c.y + 8.0, 84.0, 30.0), "Ignorer", false, Q::Ignore(f));
    }
    unsafe fn reglages(&mut self, r: R, a: &Atelier) {
        let c = match &self.ecran { Some(e) => a.chemin_pour(e), None => a.b.choix.clone() };
        let Some(f) = a.b.fond(&c).cloned() else { return };
        self.g.txt(&f.nom, R::new(r.x, r.y, r.w - 80.0, 24.0), 14.5, 650, Al::G, bl(0.97));
        self.puce(R::new(r.right() - 74.0, r.y, 74.0, 24.0), "Par défaut", false, Q::Defaut);
        let mut y = r.y + 32.0;
        if !f.credit.is_empty() { self.g.txt(&f.credit, R::new(r.x, y - 6.0, r.w, 16.0), 10.5, 500, Al::G, bl(0.45)); y += 14.0; }
        if !f.erreur.is_empty() { self.g.txt(&f.erreur, R::new(r.x, y - 4.0, r.w, 18.0), 11.0, 600, Al::G, bl(0.85)); y += 18.0; }
        self.g.txt(if a.b.souris { "Réagit à la souris" } else { "Réagit à la souris (coupé en bas à droite)" }, R::new(r.x, y, r.w, 18.0), 11.0, 600, Al::G, bl(0.5));
        let w = (r.w - 5.0) / 2.0;
        for (i, (n, on)) in [("Profondeur", f.parallaxe), ("Ondes d'eau", f.ondes), ("Lampe", f.halo), ("Traînée", f.trainee)].into_iter().enumerate() { let on = on && a.b.souris; self.puce(R::new(r.x + (i % 2) as f32 * (w + 5.0), y + 21.0 + (i / 2) as f32 * 32.0, w, 27.0), n, on, Q::Effet(i as u8)); }
        y += 92.0;
        let pc = |v: f32| format!("{:.0} %", v * 100.0);
        for (n, t, v, x) in [if f.ascii().is_some() { (6u8, "Intensité", f.intensite / 2.0, pc(f.intensite)) } else { (0u8, "Force des effets", f.force / 2.0, pc(f.force)) }, (1, "Luminosité", f.lumiere / 1.5, pc(f.lumiere)), (2, "Couleurs", f.saturation / 2.0, if f.saturation < 0.01 { "Noir et blanc".into() } else { pc(f.saturation) }), if f.ascii().is_some() { (5, "Taille des caractères", (f.taille - 0.5) / 1.5, pc(f.taille)) } else { (3, "Flou", f.flou, pc(f.flou)) }, (4, "Vitesse", (f.vitesse - 0.25) / 1.75, format!("× {}", virg(f.vitesse as f64, 2)))] { self.curseur(r.x, y, r.w, t, v, &x, n); y += 41.0; }
        y += 2.0;
        if f.scene().is_some() || f.chemin.ends_with(".hlsl") {
            self.g.txt(if f.ascii().is_some() { "Teinte (blanc : couleurs d'origine)" } else { "Teinte" }, R::new(r.x, y, r.w, 18.0), 11.0, 600, Al::G, bl(0.5));
            for (i, t) in TEINTES.iter().enumerate() {
                let c = R::new(r.x + i as f32 * 40.0, y + 20.0, 32.0, 32.0);
                self.g.rond(c.cx(), c.cy(), 11.0, windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F { r: t[0], g: t[1], b: t[2], a: 1.0 });
                if f.teinte == i { self.g.cercle(c.cx(), c.cy(), 14.5, bl(0.95), 1.8); }
                self.z.push((c, Q::Teinte(i)));
            }
        } else {
            let k = |n: &'static str, t: &str| (t.to_string(), f.cadrage == n, Q::Cadre(n));
            self.rang(r.x, y, "Cadrage", r.w, vec![k("remplir", "Remplir"), k("ajuster", "Ajuster"), k("etirer", "Étirer")]);
        }
        y += 58.0;
        if f.ascii().is_some() { let n = a.b.ascii_s; self.rang(r.x, y, "Images par seconde des fonds ASCII", r.w, [15, 30, 60].map(|k| (k.to_string(), n == k, Q::AsciiS(k))).to_vec()); y += 54.0; }
        let e = a.noms_ecrans();
        if e.len() > 1 {
            let mut l = vec![("Tous".to_string(), self.ecran.is_none(), Q::Ecran(None))];
            for (i, n) in e.into_iter().take(3).enumerate() { l.push((format!("Écran {}", i + 1), self.ecran.as_ref() == Some(&n), Q::Ecran(Some(n)))); }
            self.rang(r.x, y, "Appliquer à", r.w, l);
        }
    }
    unsafe fn bas(&mut self, r: R, a: &Atelier) {
        let b = &a.b;
        let g = 22.0;
        let c = (r.w - 2.0 * g) / 3.0;
        self.rang(r.x, r.y, "Images par seconde", c, [15, 30, 60, 120].map(|n| (n.to_string(), b.images_s == n, Q::Images(n))).to_vec());
        self.rang(r.x + c + g, r.y, "Fenêtre agrandie (en plein écran : toujours en pause)", c, vec![("Mettre en pause".into(), b.pause_agrandie, Q::Agrandie(true)), ("Continuer".into(), !b.pause_agrandie, Q::Agrandie(false))]);
        self.rang(r.x + 2.0 * (c + g), r.y, "Sur batterie", c, ["Continuer", "Ralentir", "Pause"].iter().enumerate().map(|(i, t)| (t.to_string(), b.batterie == i as u8, Q::Batterie(i as u8))).collect());
        let y = r.y + 60.0;
        self.rang(r.x, y, "Changer de fond", c, [(0, "Jamais"), (10, "10 min"), (30, "30 min"), (60, "1 h")].map(|(n, t)| (t.to_string(), b.rotation_min == n, Q::Rotation(n))).to_vec());
        let v = b.volume;
        self.curseur(r.x + c + g, y + 2.0, c, "Son des vidéos", v, &if v <= 0.0 { "Muet".to_string() } else { format!("{:.0} %", v * 100.0) }, 9);
        self.rang(r.x + 2.0 * (c + g), y, "Effets de souris, pour tous les fonds", c, vec![("Activés".into(), b.souris, Q::Souris(true)), ("Désactivés".into(), !b.souris, Q::Souris(false))]);
    }
    unsafe fn pointe(&mut self, l: LPARAM) { self.souris = ((l.0 & 0xFFFF) as i16 as f32 / self.ech, (l.0 >> 16 & 0xFFFF) as i16 as f32 / self.ech); }
    fn cible(&self) -> Option<(R, Q)> { self.z.iter().rev().find(|z| z.0.has(self.souris.0, self.souris.1)).cloned() }
    unsafe fn regle(&mut self, a: &mut Atelier, n: u8, r: R) {
        let v = ((self.souris.0 - r.x) / r.w).clamp(0.0, 1.0);
        if n == 9 { a.b.volume = if v < 0.02 { 0.0 } else { v }; return; }
        // les valeurs neutres attirent le curseur
        let aimant = |v: f32| if (v - 1.0).abs() < 0.05 { 1.0 } else { v };
        let e = self.ecran.clone();
        let c = match &e { Some(e) => a.chemin_pour(e), None => a.b.choix.clone() };
        if let Some(f) = a.b.liste.iter_mut().find(|f| f.chemin == c) { match n { 0 => f.force = aimant(v * 2.0), 1 => f.lumiere = aimant((v * 1.5).max(0.05)), 2 => f.saturation = aimant(v * 2.0), 3 => f.flou = v, 5 => f.taille = aimant(0.5 + v * 1.5), 6 => f.intensite = aimant(v * 2.0), _ => f.vitesse = aimant(0.25 + v * 1.75) } }
        a.repeint();
    }
}
unsafe fn agit(q: Q) {
    match q {
        Q::Ferme => { if let Some(h) = avec(|g| g.h) { let _ = DestroyWindow(h); } return; }
        Q::Reduit => { if let Some(h) = avec(|g| g.h) { let _ = ShowWindow(h, SW_MINIMIZE); } return; }
        Q::Allume => { if let Some(on) = atelier(|a| { let v = !a.actif; a.active(v); v }) { previent(on); } }
        Q::Ajoute => { parcourt(); return; }
        Q::Genre(n) => { avec(|g| { g.genre = n; g.defile = 0.0; }); rafraichit(); return; }
        Q::Onglet(n) => {
            avec(|g| { g.onglet = n; g.defile = 0.0; });
            if n == 1 { commande(Ordre::Workshop); }
            if n == 2 { let e = cat().lock().unwrap(); let vide = e.res.is_empty() && !e.occupe; drop(e); if vide { commande(Ordre::Cherche(false)); } }
        }
        Q::Relit => commande(Ordre::Workshop),
        Q::Source(s) => { { let mut e = cat().lock().unwrap(); if e.source == s { return; } e.source = s; e.res.clear(); } avec(|g| g.defile = 0.0); commande(Ordre::Cherche(false)); }
        Q::Cherche => { avec(|g| g.defile = 0.0); commande(Ordre::Cherche(false)); }
        Q::Suite => { if !cat().lock().unwrap().occupe { commande(Ordre::Cherche(true)); } }
        Q::Champ => return,
        Q::Site(u) => { lance(u.into(), String::new()); return; }
        Q::Garde(f) => { cat().lock().unwrap().recus.retain(|x| x != &f); depose(&[f]); }
        Q::Ignore(f) => cat().lock().unwrap().recus.retain(|x| x != &f),
        // sur le disque : tout de suite. En ligne : une fois téléchargé
        Q::Trouve(i) => { if i.fichier.starts_with("https://") { commande(Ordre::Prend(*i)); } else { let v = cat().lock().unwrap().vig.get(&i.id).cloned(); adopte(&i.fichier, &i.titre, &i.credit, v.as_ref()); } }
        q => {
            let ecran = avec(|g| g.ecran.clone()).flatten();
            let mut allume = false;
            atelier(|a| {
                let c = match &ecran { Some(e) => a.chemin_pour(e), None => a.b.choix.clone() };
                let mut choisit = false;
                match &q {
                    Q::Prend(c) => {
                        if let Some(f) = a.b.liste.iter_mut().find(|f| &f.chemin == c) { f.erreur.clear(); }
                        match &ecran { Some(e) => { a.b.par_ecran.insert(e.clone(), c.clone()); } None => { a.b.choix = c.clone(); a.b.par_ecran.clear(); } }
                        choisit = true;
                        if !a.actif { a.active(true); allume = true; choisit = false; }
                    }
                    Q::Retire(c) => { a.b.liste.retain(|f| &f.chemin != c); a.b.par_ecran.retain(|_, v| v != c); if &a.b.choix == c { a.b.choix = "scene:caracteres".into(); } choisit = true; }
                    Q::Images(n) => a.b.images_s = *n, Q::Agrandie(v) => a.b.pause_agrandie = *v, Q::Batterie(n) => a.b.batterie = *n, Q::Rotation(n) => a.b.rotation_min = *n, Q::Souris(v) => a.b.souris = *v, Q::AsciiS(n) => { a.b.ascii_s = *n; a.b.images_s = a.b.images_s.max(*n); }
                    q => if let Some(f) = a.b.liste.iter_mut().find(|f| f.chemin == c) { match q {
                        Q::Effet(0) => f.parallaxe = !f.parallaxe, Q::Effet(1) => f.ondes = !f.ondes, Q::Effet(2) => f.halo = !f.halo, Q::Effet(_) => f.trainee = !f.trainee,
                        Q::Cadre(n) => f.cadrage = n.to_string(), Q::Teinte(n) => f.teinte = *n,
                        Q::Defaut => { let s = f.scene().is_some(); *f = Fond { chemin: f.chemin.clone(), nom: f.nom.clone(), parallaxe: !s, ondes: !s, ..Default::default() }; }
                        _ => {} } },
                }
                a.b.ecrit();
                if choisit && a.actif { a.choisit(); }
                a.repeint();
            });
            if let Q::Ecran(e) = q { avec(|g| g.ecran = e); }
            if allume { previent(true); }
        }
    }
    rafraichit();
}
/// Sélecteur de fichiers de Windows, à part pour que le fond continue de bouger.
unsafe fn parcourt() {
    std::thread::spawn(|| unsafe {
        use windows::Win32::System::Com::*;
        use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let l = (|| -> Result<Vec<String>> {
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            d.SetOptions(FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM)?;
            let t = HSTRING::from(VIDEOS.iter().chain(&IMAGES).chain(&["hlsl"]).map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";"));
            d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("Vidéos, GIF, images"), pszSpec: PCWSTR(t.as_ptr()) }])?;
            d.Show(None)?;
            let r = d.GetResults()?;
            let mut v = vec![];
            for i in 0..r.GetCount()? { let n = r.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?; v.push(n.to_string().unwrap_or_default()); CoTaskMemFree(Some(n.0 as _)); }
            Ok(v)
        })();
        if let (Ok(l), Ok(h)) = (l, FindWindowW(CLASSE, None)) { for f in l { let mut u: Vec<u16> = f.encode_utf16().collect(); let d = windows::Win32::System::DataExchange::COPYDATASTRUCT { dwData: 0, cbData: (u.len() * 2) as u32, lpData: u.as_mut_ptr() as _ }; SendMessageW(h, WM_COPYDATA, Some(WPARAM(0)), Some(LPARAM(&d as *const _ as isize))); } }
    });
}
pub unsafe extern "system" fn p_galerie(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_NCHITTEST => {
            let mut r = RECT::default();
            let _ = GetWindowRect(h, &mut r);
            let (x, y) = ((l.0 & 0xFFFF) as i16 as i32 - r.left, (l.0 >> 16 & 0xFFFF) as i16 as i32 - r.top);
            // l'en-tête sert de poignée, sauf ses boutons
            let t = avec(|g| { let (x, y) = (x as f32 / g.ech, y as f32 / g.ech); y < O + 56.0 && !g.z.iter().any(|z| z.0.has(x, y)) }).unwrap_or(false);
            return LRESULT(if t { HTCAPTION } else { HTCLIENT } as isize);
        }
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            let _ = TrackMouseEvent(&mut t);
            let r = atelier(|a| avec(|g| { let av = g.cible(); g.pointe(l); if let Some((n, r)) = g.tire { g.regle(a, n, r); return true; } av != g.cible() })).flatten().unwrap_or(false);
            if r { rafraichit(); }
        }
        x if x == 0x02A3 /* WM_MOUSELEAVE */ => { avec(|g| g.souris = (-1.0, -1.0)); rafraichit(); }
        WM_LBUTTONDOWN => { atelier(|a| avec(|g| { g.pointe(l); if let Some((r, Q::Curseur(n))) = g.cible() { g.tire = Some((n, r)); SetCapture(h); g.regle(a, n, r); } })); rafraichit(); }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            let q = avec(|g| { g.pointe(l); if g.tire.take().is_some() { return None; } g.cible() }).flatten();
            match q { Some((_, q)) => agit(q), None => { atelier(|a| a.b.ecrit()); rafraichit(); } }
        }
        WM_MOUSEWHEEL => { avec(|g| g.defile -= (w.0 >> 16) as i16 as f32 / 120.0 * 78.0); rafraichit(); }
        WM_CHAR if avec(|g| g.onglet == 0).unwrap_or(false) => {
            if let Some(c) = char::from_u32(w.0 as u32) { avec(|g| { if c == '\u{8}' { g.texte.pop(); } else if !c.is_control() && g.texte.chars().count() < 40 { g.texte.push(c); } g.defile = 0.0; }); rafraichit(); }
        }
        WM_CHAR if avec(|g| g.onglet == 2).unwrap_or(false) => {
            if let Some(c) = char::from_u32(w.0 as u32) {
                if c == '\r' { agit(Q::Cherche); } else {
                    { let mut e = cat().lock().unwrap(); if c == '\u{8}' { e.texte.pop(); } else if !c.is_control() && e.texte.chars().count() < 60 { e.texte.push(c); } }
                    rafraichit();
                }
            }
        }
        WM_KEYDOWN if w.0 as u16 == VK_ESCAPE.0 => { let _ = DestroyWindow(h); }
        WM_DROPFILES => {
            let d = HDROP(w.0 as *mut _);
            let v: Vec<String> = (0..DragQueryFileW(d, u32::MAX, None)).map(|i| { let mut b = [0u16; 2048]; DragQueryFileW(d, i, Some(&mut b)); wz(&b) }).collect();
            DragFinish(d);
            depose(&v);
        }
        WM_SIZE if w.0 as u32 != SIZE_MINIMIZED => { rafraichit(); return DefWindowProcW(h, m, w, l); }
        WM_CLOSE => { let _ = DestroyWindow(h); }
        WM_DESTROY => {
            catalogue::VEILLE.store(false, std::sync::atomic::Ordering::Relaxed);
            GA.with(|g| if let Ok(mut g) = g.try_borrow_mut() { *g = None; });
            // sans fond ni galerie, le processus n'a plus de raison d'être
            if atelier(|a| { a.b.ecrit(); !a.actif }).unwrap_or(false) { PostQuitMessage(0); }
        }
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
